use super::{Change, Error, ExtensionService, Permission, Principal, origin};
use crate::{
    config::mail,
    db::{extensions, panel_settings},
    types::patch::Patch,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{Executor, Postgres};
use url::Url;

#[derive(Serialize)]
pub struct Hosting {
    pub origin: Option<String>,
    revision: String,
    #[serde(skip)]
    panel: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    #[serde(default)]
    origin: Patch<String>,
}

pub fn check_separation(panel: &Url, assets: Option<&str>) -> Result<(), &'static str> {
    if let Some(assets) = assets {
        let url = Url::parse(assets).map_err(|_| "Invalid extension origin")?;
        // Cookies are shared across ports on the same hostname.
        if url.host() == panel.host() {
            return Err("Use a separate hostname for the panel and extension pages");
        }
    }
    Ok(())
}

impl Hosting {
    pub fn require(self) -> Result<(String, String), Error> {
        let assets = self.origin.ok_or(Error::Conflict(
            "Set up extension hosting before enabling extensions",
        ))?;
        let panel = mail::frontend(&self.panel).map_err(Error::Validation)?;
        check_separation(&panel, Some(&assets)).map_err(Error::Conflict)?;
        let panel = panel.origin().ascii_serialization();
        if origin(&assets).as_deref() != Some(&assets) || origin(&panel).is_none() {
            return Err(Error::Conflict("Invalid extension hosting configuration"));
        }
        Ok((assets, panel))
    }
}

pub(super) async fn read<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<Hosting, Error> {
    let (panel, origin, revision) = panel_settings::extension_host(executor).await?;
    Ok(Hosting {
        origin,
        panel,
        revision: revision.to_string(),
    })
}

impl ExtensionService {
    pub async fn hosting(&self) -> Result<Hosting, Error> {
        read(self.context.pool()).await
    }

    pub async fn update_host(
        &self,
        user: &Principal,
        expected: i64,
        input: Update,
    ) -> Result<Hosting, Error> {
        let (mut tx, actor) = self.context.begin(user, Permission::ExtensionsHost).await?;
        actor.require(Permission::ExtensionsView)?;
        let mut settings = panel_settings::current(&mut *tx).await?;
        let stale = Error::Conflict("Panel settings changed. Refresh before editing the origin.");
        if settings.revision != expected {
            return Err(stale);
        }

        let next = match input.origin {
            Patch::Unchanged => return Err(Error::Validation("Specify an origin or null")),
            Patch::Clear => None,
            Patch::Set(value) => {
                let value = value.trim();
                let invalid =
                    Error::Validation("Use an HTTPS origin without a path, or HTTP on loopback");
                let Some((_, authority)) = value.split_once("://") else {
                    return Err(invalid);
                };
                if value.chars().any(char::is_control)
                    || authority
                        .strip_suffix('/')
                        .unwrap_or(authority)
                        .contains(['/', '\\', '@'])
                {
                    return Err(invalid);
                }
                Some(
                    origin(value)
                        .filter(|url| url.len() <= 2048)
                        .ok_or(invalid)?,
                )
            }
        };
        if settings.extension_origin == next {
            return Err(Error::Validation("The extension origin has not changed"));
        }
        let panel = mail::frontend(&settings.frontend_url).map_err(Error::Validation)?;
        check_separation(&panel, next.as_deref()).map_err(Error::Validation)?;
        let previous = settings.extension_origin;
        settings.extension_origin = next;
        let revision = panel_settings::update(&mut tx, &settings)
            .await?
            .ok_or(stale)?;
        extensions::invalidate_host(&mut tx, self.context.next_id()?).await?;
        self.context
            .record(
                &mut tx,
                Change {
                    actor: *user,
                    resource: "panel_settings",
                    resource_id: settings.id,
                    action: "panel_settings.updated",
                    details: json!({
                        "fields": ["extension_origin"],
                        "previous_origin": previous,
                        "origin": settings.extension_origin,
                    }),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(Hosting {
            origin: settings.extension_origin,
            panel: settings.frontend_url,
            revision: revision.to_string(),
        })
    }
}

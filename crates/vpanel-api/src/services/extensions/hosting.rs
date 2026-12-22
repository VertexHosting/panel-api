use super::{AuditEvent, ExtensionService, Permission, Principal, ServiceError, origin};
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
pub struct ExtensionHost {
    pub origin: Option<String>,
    revision: String,
    #[serde(skip)]
    panel: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateExtensionHostInput {
    #[serde(default)]
    origin: Patch<String>,
}

impl ExtensionHost {
    pub fn require(self) -> Result<(String, String), ServiceError> {
        let assets = self.origin.ok_or(ServiceError::Conflict(
            "Set up extension hosting before enabling extensions",
        ))?;
        let panel = mail::frontend(&self.panel).map_err(ServiceError::Validation)?;
        check_separation(&panel, Some(&assets)).map_err(ServiceError::Conflict)?;
        let panel = panel.origin().ascii_serialization();
        if origin(&assets).as_deref() != Some(&assets) || origin(&panel).is_none() {
            return Err(ServiceError::Conflict(
                "Invalid extension hosting configuration",
            ));
        }
        Ok((assets, panel))
    }
}

impl ExtensionService {
    pub async fn get_extension_host(&self) -> Result<ExtensionHost, ServiceError> {
        read(self.context.pool()).await
    }

    pub async fn update_extension_host(
        &self,
        user: &Principal,
        expected: i64,
        input: UpdateExtensionHostInput,
    ) -> Result<ExtensionHost, ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ExtensionsHost)
            .await?;
        actor.require(Permission::ExtensionsView)?;
        let mut settings = panel_settings::get_panel_settings(&mut *tx).await?;
        let stale =
            ServiceError::Conflict("Panel settings changed. Refresh before editing the origin.");
        if settings.revision != expected {
            return Err(stale);
        }

        let next = match input.origin {
            Patch::Unchanged => return Err(ServiceError::Validation("Specify an origin or null")),
            Patch::Clear => None,
            Patch::Set(value) => {
                let value = value.trim();
                let invalid = ServiceError::Validation(
                    "Use an HTTPS origin without a path, or HTTP on loopback",
                );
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
            return Err(ServiceError::Validation(
                "The extension origin has not changed",
            ));
        }
        let panel = mail::frontend(&settings.frontend_url).map_err(ServiceError::Validation)?;
        check_separation(&panel, next.as_deref()).map_err(ServiceError::Validation)?;
        let previous = settings.extension_origin;
        settings.extension_origin = next;
        let revision = panel_settings::update_panel_settings(&mut tx, &settings)
            .await?
            .ok_or(stale)?;
        extensions::invalidate_host_tickets(&mut tx, self.context.next_id()?).await?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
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
        Ok(ExtensionHost {
            origin: settings.extension_origin,
            panel: settings.frontend_url,
            revision: revision.to_string(),
        })
    }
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

pub(super) async fn read<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<ExtensionHost, ServiceError> {
    let (panel, origin, revision) = panel_settings::get_extension_host(executor).await?;
    Ok(ExtensionHost {
        origin,
        panel,
        revision: revision.to_string(),
    })
}

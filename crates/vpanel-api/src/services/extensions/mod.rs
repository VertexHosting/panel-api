pub mod hosting;
pub mod package;
pub mod runtime;

use super::{
    access::Actor,
    context::{Change, Error, ServiceContext},
    sessions::Principal,
};
use crate::{
    db::extensions::{self, Summary},
    permissions::Permission,
    security::tokens::{Token, digest},
    types::{id::Snowflake, patch::Patch},
};
use package::Package;
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::{Host, Url};

pub struct ExtensionService {
    context: ServiceContext,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    all_users: bool,
    user_ids: Vec<Snowflake>,
    #[serde(default)]
    api_url: Patch<String>,
}

pub enum Edit<'a> {
    Replace(&'a Package, &'a [u8]),
    Configure(Settings),
    RotateSecret,
    Delete,
}

#[derive(Serialize)]
pub struct Saved {
    id: String,
    revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    secret: Option<String>,
}

// Only a canonical origin can be interpolated into the frame's CSP.
pub fn origin(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    let local = match url.host()? {
        Host::Domain(name) => {
            if !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            {
                return None;
            }
            name == "localhost"
        }
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    if !(url.scheme() == "https" || (local && url.scheme() == "http"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

impl ExtensionService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list(&self, viewer: &Actor) -> Result<Vec<Summary>, Error> {
        let show_names = viewer.require(Permission::UsersView).is_ok();
        Ok(extensions::list(self.context.pool(), show_names).await?)
    }

    pub async fn download(&self, id: i64) -> Result<Vec<u8>, Error> {
        extensions::download(self.context.pool(), id)
            .await?
            .ok_or(Error::NotFound("Extension not found"))
    }

    pub async fn install(
        &self,
        user: &Principal,
        package: &Package,
        bytes: &[u8],
    ) -> Result<Saved, Error> {
        let id = self.context.next_id()?;
        let hash = hex::encode(digest(bytes));
        let (mut tx, actor) = self
            .context
            .begin(user, Permission::ExtensionsInstall)
            .await?;
        actor.require(Permission::ExtensionsView)?;
        extensions::store(&mut tx, id, package, bytes, &hash, false).await?;
        self.context
            .record(
                &mut tx,
                Change {
                    actor: *user,
                    resource: "extension",
                    resource_id: id,
                    action: "extension.installed",
                    details: json!({"slug": package.manifest.id, "sha256": hash}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(Saved {
            id: id.to_string(),
            revision: id.to_string(),
            secret: None,
        })
    }

    pub async fn edit(
        &self,
        user: &Principal,
        id: i64,
        expected: i64,
        edit: Edit<'_>,
    ) -> Result<Saved, Error> {
        let permission = match edit {
            Edit::Replace(..) => Permission::ExtensionsInstall,
            Edit::Configure(_) => Permission::ExtensionsManage,
            Edit::RotateSecret => Permission::ExtensionsSecrets,
            Edit::Delete => Permission::ExtensionsDelete,
        };
        let (mut tx, actor) = self.context.begin(user, permission).await?;
        actor.require(Permission::ExtensionsView)?;
        let current = extensions::lock(&mut tx, id)
            .await?
            .ok_or(Error::NotFound("Extension not found"))?;
        if current.revision != expected {
            return Err(Error::Conflict(
                "Extension changed. Refresh before editing it.",
            ));
        }
        let revision = self.context.next_id()?;
        let removing = matches!(edit, Edit::Delete);
        let mut secret = None;
        let mut details = json!({"slug": current.slug, "previous_revision": expected.to_string()});
        let action = match edit {
            Edit::Replace(package, bytes) => {
                if current.enabled {
                    actor.require(Permission::ExtensionsManage)?;
                }
                if current.slug != package.manifest.id {
                    return Err(Error::Validation(
                        "Replacement must have the same extension ID",
                    ));
                }
                let hash = hex::encode(digest(bytes));
                extensions::store(&mut tx, id, package, bytes, &hash, true).await?;
                details["sha256"] = json!(hash);
                "extension.replaced"
            }
            Edit::Configure(settings) => {
                if settings.enabled && !current.enabled {
                    hosting::read(&mut *tx).await?.require()?;
                }
                let api = settings
                    .api_url
                    .resolve(current.api_url.clone())
                    .map(|value| {
                        origin(&value).ok_or(Error::Validation(
                            "Enter an HTTPS backend origin without a path",
                        ))
                    })
                    .transpose()?;
                if settings.enabled
                    && api.is_some()
                    && (api != current.api_url || !current.has_secret)
                {
                    return Err(Error::Conflict(
                        "Save the backend while disabled and issue a secret before enabling",
                    ));
                }
                let users: Vec<_> = settings.user_ids.into_iter().map(|id| id.0).collect();
                if settings.all_users && !users.is_empty() {
                    return Err(Error::Validation("Choose all users or individual accounts"));
                }
                if !extensions::configure(
                    &mut tx,
                    id,
                    settings.enabled,
                    settings.all_users,
                    &users,
                    api.as_deref(),
                )
                .await?
                {
                    return Err(Error::Validation(
                        "User IDs must be unique and refer to existing accounts",
                    ));
                }
                details["all_users"] = json!(settings.all_users);
                details["user_count"] = json!(users.len());
                details["enabled"] = json!(settings.enabled);
                details["api_url"] = json!(api);
                "extension.configured"
            }
            Edit::RotateSecret => {
                if current.api_url.is_none() {
                    return Err(Error::Conflict("Set the backend origin first"));
                }
                let token = Token::extension_secret()?;
                extensions::rotate(&mut tx, id, &token.hash).await?;
                secret = Some(token.raw);
                "extension.secret_rotated"
            }
            Edit::Delete => {
                extensions::delete(&mut tx, id).await?;
                "extension.deleted"
            }
        };
        if !removing {
            extensions::invalidate(&mut tx, id, revision).await?;
        }
        self.context
            .record(
                &mut tx,
                Change {
                    actor: *user,
                    resource: "extension",
                    resource_id: id,
                    action,
                    details,
                },
            )
            .await?;
        tx.commit().await?;
        Ok(Saved {
            id: id.to_string(),
            revision: revision.to_string(),
            secret,
        })
    }
}

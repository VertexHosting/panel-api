pub mod hosting;
pub mod package;
pub mod runtime;

use super::{
    access::Actor,
    context::{AuditEvent, ServiceContext, ServiceError},
    sessions::Principal,
};
use crate::{
    db::extensions::{self, ExtensionSummary},
    permissions::Permission,
    security::tokens::{Token, digest},
    types::{id::Snowflake, patch::Patch},
};
use package::Package;
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::{Host, Url};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionSettings {
    pub enabled: bool,
    all_users: bool,
    user_ids: Vec<Snowflake>,
    #[serde(default)]
    api_url: Patch<String>,
}

pub enum ExtensionEdit<'a> {
    Replace(&'a Package, &'a [u8]),
    Configure(ExtensionSettings),
    RotateSecret,
    Delete,
}

#[derive(Serialize)]
pub struct SavedExtension {
    id: String,
    revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    secret: Option<String>,
}

pub struct ExtensionService {
    context: ServiceContext,
}

impl ExtensionService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list_extensions(
        &self,
        viewer: &Actor,
    ) -> Result<Vec<ExtensionSummary>, ServiceError> {
        let show_names = viewer.require(Permission::UsersView).is_ok();
        Ok(extensions::list_extensions(self.context.pool(), show_names).await?)
    }

    pub async fn download_extension(&self, id: i64) -> Result<Vec<u8>, ServiceError> {
        extensions::download_extension(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("Extension not found"))
    }

    pub async fn install_extension(
        &self,
        user: &Principal,
        package: &Package,
        bytes: &[u8],
    ) -> Result<SavedExtension, ServiceError> {
        let id = self.context.next_id()?;
        let hash = hex::encode(digest(bytes));
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ExtensionsInstall)
            .await?;
        actor.require(Permission::ExtensionsView)?;
        extensions::store_extension(&mut tx, id, package, bytes, &hash, false).await?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *user,
                    resource: "extension",
                    resource_id: id,
                    action: "extension.installed",
                    details: json!({"slug": package.manifest.id, "sha256": hash}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(SavedExtension {
            id: id.to_string(),
            revision: id.to_string(),
            secret: None,
        })
    }

    pub async fn edit_extension(
        &self,
        user: &Principal,
        id: i64,
        expected: i64,
        edit: ExtensionEdit<'_>,
    ) -> Result<SavedExtension, ServiceError> {
        let permission = match edit {
            ExtensionEdit::Replace(..) => Permission::ExtensionsInstall,
            ExtensionEdit::Configure(_) => Permission::ExtensionsManage,
            ExtensionEdit::RotateSecret => Permission::ExtensionsSecrets,
            ExtensionEdit::Delete => Permission::ExtensionsDelete,
        };
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, permission)
            .await?;
        actor.require(Permission::ExtensionsView)?;
        let current = extensions::lock_extension(&mut tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Extension not found"))?;
        if current.revision != expected {
            return Err(ServiceError::Conflict(
                "Extension changed. Refresh before editing it.",
            ));
        }
        let revision = self.context.next_id()?;
        let removing = matches!(edit, ExtensionEdit::Delete);
        let mut secret = None;
        let mut details = json!({"slug": current.slug, "previous_revision": expected.to_string()});
        let action = match edit {
            ExtensionEdit::Replace(package, bytes) => {
                if current.enabled {
                    actor.require(Permission::ExtensionsManage)?;
                }
                if current.slug != package.manifest.id {
                    return Err(ServiceError::Validation(
                        "Replacement must have the same extension ID",
                    ));
                }
                let hash = hex::encode(digest(bytes));
                extensions::store_extension(&mut tx, id, package, bytes, &hash, true).await?;
                details["sha256"] = json!(hash);
                "extension.replaced"
            }
            ExtensionEdit::Configure(settings) => {
                if settings.enabled && !current.enabled {
                    hosting::read(&mut *tx).await?.require()?;
                }
                let api = match settings.api_url.resolve(current.api_url.clone()) {
                    Some(value) => Some(origin(&value).ok_or(ServiceError::Validation(
                        "Enter an HTTPS backend origin without a path",
                    ))?),
                    None => None,
                };
                if settings.enabled
                    && api.is_some()
                    && (api != current.api_url || !current.has_secret)
                {
                    return Err(ServiceError::Conflict(
                        "Save the backend while disabled and issue a secret before enabling",
                    ));
                }
                let users: Vec<_> = settings.user_ids.into_iter().map(|id| id.0).collect();
                if settings.all_users && !users.is_empty() {
                    return Err(ServiceError::Validation(
                        "Choose all users or individual accounts",
                    ));
                }
                if !extensions::configure_extension(
                    &mut tx,
                    id,
                    settings.enabled,
                    settings.all_users,
                    &users,
                    api.as_deref(),
                )
                .await?
                {
                    return Err(ServiceError::Validation(
                        "User IDs must be unique and refer to existing accounts",
                    ));
                }
                details["all_users"] = json!(settings.all_users);
                details["user_count"] = json!(users.len());
                details["enabled"] = json!(settings.enabled);
                details["api_url"] = json!(api);
                "extension.configured"
            }
            ExtensionEdit::RotateSecret => {
                if current.api_url.is_none() {
                    return Err(ServiceError::Conflict("Set the backend origin first"));
                }
                let token = Token::extension_secret()?;
                extensions::rotate_extension_secret(&mut tx, id, &token.hash).await?;
                secret = Some(token.raw);
                "extension.secret_rotated"
            }
            ExtensionEdit::Delete => {
                extensions::delete_extension(&mut tx, id).await?;
                "extension.deleted"
            }
        };
        if !removing {
            extensions::invalidate_extension_tickets(&mut tx, id, revision).await?;
        }
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *user,
                    resource: "extension",
                    resource_id: id,
                    action,
                    details,
                },
            )
            .await?;
        tx.commit().await?;
        Ok(SavedExtension {
            id: id.to_string(),
            revision: revision.to_string(),
            secret,
        })
    }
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

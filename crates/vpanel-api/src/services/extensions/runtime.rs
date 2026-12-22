use super::{ExtensionService, ServiceError};
use crate::{
    db::{
        Transaction,
        extensions::{self, ExtensionAsset},
        instances,
    },
    permissions::Permission,
    security::tokens::{self, Token},
    services::{
        access::{AccessError::Unauthorized, Actor},
        instances::InstanceScope,
        sessions::{Principal, UserSession},
    },
    types::id::Snowflake,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchExtensionInput {
    revision: Snowflake,
    instance_id: Option<Snowflake>,
}

#[derive(Serialize)]
pub struct ExtensionIdentity {
    user_id: String,
    instance_id: Option<String>,
}

pub enum ExtensionTicketKind {
    Frame,
    Code,
}

impl ExtensionService {
    pub async fn get_extension_source(
        &self,
        id: i64,
    ) -> Result<extensions::EditorSource, ServiceError> {
        extensions::get_extension_source(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("Extension not found"))
    }

    pub async fn preview_extension_draft(
        &self,
        user: &Principal,
        package: &super::package::Package,
    ) -> Result<String, ServiceError> {
        let session = user.session()?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ExtensionsInstall)
            .await?;
        actor.require(Permission::ExtensionsView)?;
        let (origin, _) = super::hosting::read(&mut *tx).await?.require()?;
        let ticket = Token::extension_preview()?;
        extensions::preview_extension_draft(&mut tx, session.session_id, &ticket.hash, package)
            .await?;
        tx.commit().await?;
        Ok(format!("{origin}/{}", ticket.raw))
    }

    pub async fn list_available_extensions(
        &self,
        user: &Principal,
    ) -> Result<Vec<Value>, ServiceError> {
        Ok(
            extensions::list_available_extensions(self.context.pool(), user.session()?.user_id)
                .await?,
        )
    }

    pub async fn issue_extension_ticket(
        &self,
        user: &Principal,
        slug: &str,
        launch: LaunchExtensionInput,
        ticket: ExtensionTicketKind,
    ) -> Result<(String, String), ServiceError> {
        let session = user.session()?;
        let mut tx = self.context.pool().begin().await?;
        let actor = self.context.access.reload_actor(&mut tx, user).await?;
        let id = extensions::lock_available_extension_id(
            &mut tx,
            slug,
            launch.revision.0,
            session.user_id,
            matches!(ticket, ExtensionTicketKind::Code),
            launch.instance_id.is_some(),
        )
        .await?
        .ok_or(ServiceError::NotFound(
            "Extension unavailable. Refresh and try again.",
        ))?;
        // The extension row stays locked until commit, including during host changes.
        let (origin, _) = super::hosting::read(&mut *tx).await?.require()?;
        let instance = launch.instance_id.map(|id| id.0);
        check_instance(&mut tx, &actor, instance).await?;
        let (kind, token) = match ticket {
            ExtensionTicketKind::Frame => ("frame", Token::extension_frame()?),
            ExtensionTicketKind::Code => ("code", Token::extension_code()?),
        };
        extensions::issue_extension_ticket(
            &mut tx,
            id,
            session.session_id,
            instance,
            &token.hash,
            kind,
        )
        .await?;
        tx.commit().await?;
        Ok((origin, token.raw))
    }

    pub async fn get_extension_asset(
        &self,
        ticket: &str,
        path: &str,
    ) -> Result<ExtensionAsset, ServiceError> {
        let missing = || ServiceError::NotFound("Asset not found");
        if let Some(hash) = tokens::extension_preview_hash(ticket) {
            return extensions::get_extension_preview_asset(
                self.context.pool(),
                &hash,
                &format!("dist/{path}"),
            )
            .await?
            .ok_or_else(missing);
        }
        let hash = tokens::extension_frame_hash(ticket).ok_or_else(missing)?;
        extensions::get_extension_asset(self.context.pool(), &hash, &format!("dist/{path}"))
            .await?
            .ok_or_else(missing)
    }

    pub async fn exchange_extension_ticket(
        &self,
        slug: &str,
        secret: &str,
        code: &str,
    ) -> Result<ExtensionIdentity, ServiceError> {
        let secret = tokens::extension_secret_hash(secret).ok_or(Unauthorized)?;
        let code = tokens::extension_code_hash(code).ok_or(Unauthorized)?;
        let mut tx = self.context.pool().begin().await?;
        // Only the matching backend can consume a code. Even simultaneous retries get one winner.
        let claim = extensions::redeem_extension_ticket(&mut tx, slug, &secret, &code)
            .await?
            .ok_or(Unauthorized)?;
        let principal = Principal::User(UserSession {
            user_id: claim.user_id,
            session_id: claim.session_id,
        });
        let actor = self
            .context
            .access
            .reload_actor(&mut tx, &principal)
            .await?;
        let access = check_instance(&mut tx, &actor, claim.instance_id).await;
        tx.commit().await?;
        access?;
        Ok(ExtensionIdentity {
            user_id: claim.user_id.to_string(),
            instance_id: claim.instance_id.map(|id| id.to_string()),
        })
    }
}

async fn check_instance(
    tx: &mut Transaction<'_>,
    actor: &Actor,
    instance: Option<i64>,
) -> Result<(), ServiceError> {
    if let Some(id) = instance {
        let scope = InstanceScope::Workspace;
        let row = instances::get_instance(&mut **tx, id, scope.viewer(actor)?)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        scope.require_instance_permission(actor, &row, Permission::InstancesView)?;
    }
    Ok(())
}

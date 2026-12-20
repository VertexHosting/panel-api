use super::{Error, ExtensionService};
use crate::{
    db::{
        Transaction,
        extensions::{self, Asset},
        instances,
    },
    permissions::Permission,
    security::tokens::{self, Token},
    services::{
        access::{Actor, Error::Unauthorized},
        sessions::{Principal, UserSession},
        vnodes::instances::{Scope, authorize},
    },
    types::id::Snowflake,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    revision: Snowflake,
    instance_id: Option<Snowflake>,
}

#[derive(Serialize)]
pub struct Identity {
    user_id: String,
    instance_id: Option<String>,
}

pub enum Ticket {
    Frame,
    Code,
}

async fn check_instance(
    tx: &mut Transaction<'_>,
    actor: &Actor,
    instance: Option<i64>,
) -> Result<(), Error> {
    if let Some(id) = instance {
        let scope = Scope::Workspace;
        let row = instances::get(&mut **tx, id, scope.viewer(actor)?)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;
        authorize(actor, scope, &row, Permission::InstancesView)?;
    }
    Ok(())
}

impl ExtensionService {
    pub async fn editor_source(&self, id: i64) -> Result<extensions::EditorSource, Error> {
        extensions::editor_source(self.context.pool(), id)
            .await?
            .ok_or(Error::NotFound("Extension not found"))
    }

    pub async fn preview(
        &self,
        user: &Principal,
        package: &super::package::Package,
    ) -> Result<String, Error> {
        let session = user.session()?;
        let (mut tx, actor) = self
            .context
            .begin(user, Permission::ExtensionsInstall)
            .await?;
        actor.require(Permission::ExtensionsView)?;
        let (origin, _) = super::hosting::read(&mut *tx).await?.require()?;
        let ticket = Token::extension_preview()?;
        extensions::preview(&mut tx, session.session_id, &ticket.hash, package).await?;
        tx.commit().await?;
        Ok(format!("{origin}/{}", ticket.raw))
    }

    pub async fn registry(&self, user: &Principal) -> Result<Vec<Value>, Error> {
        Ok(extensions::registry(self.context.pool(), user.session()?.user_id).await?)
    }

    pub async fn issue(
        &self,
        user: &Principal,
        slug: &str,
        launch: Launch,
        ticket: Ticket,
    ) -> Result<(String, String), Error> {
        let session = user.session()?;
        let mut tx = self.context.pool().begin().await?;
        let actor = self.context.actor_in(&mut tx, user).await?;
        let id = extensions::available(
            &mut tx,
            slug,
            launch.revision.0,
            session.user_id,
            matches!(ticket, Ticket::Code),
            launch.instance_id.is_some(),
        )
        .await?
        .ok_or(Error::NotFound(
            "Extension unavailable. Refresh and try again.",
        ))?;
        // The extension row stays locked until commit, including during host changes.
        let (origin, _) = super::hosting::read(&mut *tx).await?.require()?;
        let instance = launch.instance_id.map(|id| id.0);
        check_instance(&mut tx, &actor, instance).await?;
        let (kind, token) = match ticket {
            Ticket::Frame => ("frame", Token::extension_frame()?),
            Ticket::Code => ("code", Token::extension_code()?),
        };
        extensions::issue(&mut tx, id, session.session_id, instance, &token.hash, kind).await?;
        tx.commit().await?;
        Ok((origin, token.raw))
    }

    pub async fn asset(&self, ticket: &str, path: &str) -> Result<Asset, Error> {
        let missing = || Error::NotFound("Asset not found");
        if let Some(hash) = tokens::extension_preview_hash(ticket) {
            return extensions::preview_asset(self.context.pool(), &hash, &format!("dist/{path}"))
                .await?
                .ok_or_else(missing);
        }
        let hash = tokens::extension_frame_hash(ticket).ok_or_else(missing)?;
        extensions::asset(self.context.pool(), &hash, &format!("dist/{path}"))
            .await?
            .ok_or_else(missing)
    }

    pub async fn exchange(&self, slug: &str, secret: &str, code: &str) -> Result<Identity, Error> {
        let secret = tokens::extension_secret_hash(secret).ok_or(Unauthorized)?;
        let code = tokens::extension_code_hash(code).ok_or(Unauthorized)?;
        let mut tx = self.context.pool().begin().await?;
        // Only the matching backend can consume a code. Even simultaneous retries get one winner.
        let claim = extensions::redeem(&mut tx, slug, &secret, &code)
            .await?
            .ok_or(Unauthorized)?;
        let principal = Principal::User(UserSession {
            user_id: claim.user_id,
            session_id: claim.session_id,
        });
        let actor = self.context.actor_in(&mut tx, &principal).await?;
        let access = check_instance(&mut tx, &actor, claim.instance_id).await;
        tx.commit().await?;
        access?;
        Ok(Identity {
            user_id: claim.user_id.to_string(),
            instance_id: claim.instance_id.map(|id| id.to_string()),
        })
    }
}

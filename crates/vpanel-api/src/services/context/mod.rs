mod error;
pub mod validation;

use crate::{
    db::{Transaction, audit},
    permissions::Permission,
    services::{
        access::{AccessService, Actor},
        ids::IdService,
        sessions::Principal,
    },
};
use serde_json::{Value, json};
use sqlx::PgPool;

pub use self::error::Error;

pub struct Change {
    pub actor: Principal,
    pub resource: &'static str,
    pub resource_id: i64,
    pub action: &'static str,
    pub details: Value,
}

/// Shared database access, Snowflake IDs, permission checks and audit logging.
#[derive(Clone)]
pub struct ServiceContext {
    pool: PgPool,
    ids: IdService,
    access: AccessService,
}

impl ServiceContext {
    pub fn new(pool: PgPool, ids: IdService, access: AccessService) -> Self {
        Self { pool, ids, access }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub fn next_id(&self) -> Result<i64, Error> {
        Ok(self.ids.next()?)
    }

    pub async fn actor_in(
        &self,
        tx: &mut Transaction<'_>,
        principal: &Principal,
    ) -> Result<Actor, Error> {
        Ok(self.access.actor_in(tx, principal).await?)
    }

    pub async fn authorized(
        &self,
        principal: &Principal,
    ) -> Result<(Transaction<'_>, Actor), Error> {
        let mut transaction = self.pool.begin().await?;
        crate::db::roles::access::lock(&mut transaction).await?;
        let actor = self.actor_in(&mut transaction, principal).await?;
        Ok((transaction, actor))
    }

    pub async fn begin(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<(Transaction<'_>, Actor), Error> {
        Ok(self
            .access
            .begin_admin_mutation(principal, permission)
            .await?)
    }

    pub async fn record(
        &self,
        transaction: &mut Transaction<'_>,
        change: Change,
    ) -> Result<(), Error> {
        let mut metadata = json!({
            "resource": change.resource,
            "resource_id": change.resource_id.to_string(),
            "details": change.details,
        });

        if let Some(id) = change.actor.panel_key_id() {
            metadata["panel_api_key_id"] = json!(id.to_string());
        }
        audit::record(
            transaction,
            audit::Event {
                id: self.ids.next()?,
                actor_id: change.actor.user_id(),
                target_user_id: None,
                role_id: None,
                action: change.action,
                metadata,
            },
        )
        .await?;

        Ok(())
    }
}

mod bootstrap;
pub mod create;
mod membership;
mod model;
mod reorder;
pub mod update;
mod validation;

use crate::{
    db::{
        Transaction,
        roles::{self, audit},
    },
    permissions::{Permission, role::Kind},
    services::{
        access::{AccessService, Actor},
        ids::IdService,
        sessions::Principal,
    },
};
use serde_json::Value;
use sqlx::PgPool;

pub use self::model::Role;
pub use crate::services::access::Error;

const MAX_ROLES: usize = 1000;

struct Change {
    actor_id: Option<i64>,
    target_user_id: Option<i64>,
    role_id: Option<i64>,
    action: &'static str,
    metadata: Value,
}

#[derive(Clone)]
pub struct RoleService {
    pool: PgPool,
    ids: IdService,
    access: AccessService,
}

impl RoleService {
    pub fn new(pool: PgPool, ids: IdService, access: AccessService) -> Self {
        Self { pool, ids, access }
    }

    pub async fn list(&self) -> Result<Vec<Role>, Error> {
        roles::list(&self.pool)
            .await?
            .into_iter()
            .map(Role::try_from)
            .collect()
    }

    pub async fn get(&self, id: i64) -> Result<Role, Error> {
        let role = roles::get(&self.pool, id)
            .await?
            .ok_or(Error::NotFound("Role not found"))?;

        Role::try_from(role)
    }

    pub async fn audit_log(
        &self,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<audit::Record>, Error> {
        Ok(audit::list(&self.pool, before, limit).await?)
    }

    async fn begin_mutation(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<(Transaction<'_>, Actor), Error> {
        self.access
            .begin_admin_mutation(principal, permission)
            .await
    }

    async fn role_in(&self, transaction: &mut Transaction<'_>, id: i64) -> Result<Role, Error> {
        let role = roles::get(&mut **transaction, id)
            .await?
            .ok_or(Error::NotFound("Role not found"))?;

        Role::try_from(role)
    }

    async fn record(&self, transaction: &mut Transaction<'_>, change: Change) -> Result<(), Error> {
        audit::record(
            transaction,
            audit::Event {
                id: self.ids.next()?,
                actor_id: change.actor_id,
                target_user_id: change.target_user_id,
                role_id: change.role_id,
                action: change.action,
                metadata: change.metadata,
            },
        )
        .await?;

        Ok(())
    }
}

fn ensure_manageable(actor: &Actor, role: &Role) -> Result<(), Error> {
    if role.kind != Kind::Custom {
        return Err(Error::Forbidden(
            "System roles cannot be managed through this operation",
        ));
    }

    actor.ensure_below(role.position)?;
    actor.ensure_grantable(&role.permissions)?;
    actor.ensure_instance_grantable(&role.instance_permissions)
}

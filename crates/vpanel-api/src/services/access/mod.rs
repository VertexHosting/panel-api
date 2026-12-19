mod actor;
mod error;

use crate::{
    db::{Transaction, auth::panel_api_keys, roles},
    permissions::Permission,
    services::sessions::{Login, Principal},
};
use sqlx::PgPool;

pub use self::{
    actor::{Actor, Grant, MemberAccess},
    error::Error,
};

#[derive(Clone)]
pub struct AccessService {
    pool: PgPool,
}

impl AccessService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn actor(&self, login: &Login) -> Result<Actor, Error> {
        match login {
            Login::User(login) => {
                let roles = roles::for_member(&self.pool, login.principal.user_id).await?;
                Actor::from_token(login.principal, roles, &login.scope)
            }
            Login::PanelKey(grant) => Actor::from_panel_key(grant),
        }
    }

    pub async fn member(&self, user_id: i64) -> Result<MemberAccess, Error> {
        let user = crate::db::auth::users::by_id(&self.pool, user_id)
            .await?
            .ok_or(Error::NotFound("Member not found"))?;

        if user.deleted_at.is_some() {
            return Err(Error::NotFound("Member not found"));
        }

        let roles = roles::for_member(&self.pool, user_id).await?;

        MemberAccess::from_roles(user_id, roles)
    }

    pub async fn begin_admin_mutation(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<(Transaction<'_>, Actor), Error> {
        let mut transaction = self.pool.begin().await?;
        roles::access::lock(&mut transaction).await?;

        let actor = self.actor_in(&mut transaction, principal).await?;
        actor.require(Permission::AdminAccess)?;
        actor.require(permission)?;

        Ok((transaction, actor))
    }

    /// Administrative mutations call this after obtaining the shared access lock.
    pub async fn actor_in(
        &self,
        transaction: &mut Transaction<'_>,
        principal: &Principal,
    ) -> Result<Actor, Error> {
        match *principal {
            Principal::User(user) => {
                let scope = roles::access::active_scope(transaction, user.user_id, user.session_id)
                    .await?
                    .ok_or(Error::Unauthorized)?;
                let roles = roles::for_member(&mut **transaction, user.user_id).await?;
                Actor::from_token(user, roles, &scope)
            }
            Principal::PanelKey(id) => {
                let grant = panel_api_keys::active(transaction, id)
                    .await?
                    .ok_or(Error::Unauthorized)?;
                Actor::from_panel_key(&grant)
            }
        }
    }
}

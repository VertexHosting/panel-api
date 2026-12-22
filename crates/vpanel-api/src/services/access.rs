mod actor;
mod error;

use crate::{
    db::{Transaction, panel_api_keys, roles},
    permissions::Permission,
    services::sessions::{Login, Principal},
};
use sqlx::PgPool;

pub use self::{
    actor::{Actor, Grant, MemberAccess},
    error::AccessError,
};

#[derive(Clone)]
pub struct AccessService {
    pool: PgPool,
}

impl AccessService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn authenticate_actor(&self, login: &Login) -> Result<Actor, AccessError> {
        match login {
            Login::User(login) => {
                let roles = roles::list_user_roles(&self.pool, login.principal.user_id).await?;
                Actor::from_token(login.principal, roles, &login.scope)
            }
            Login::PanelKey(grant) => Actor::from_panel_key(grant),
        }
    }

    pub async fn get_member_access(&self, user_id: i64) -> Result<MemberAccess, AccessError> {
        let user = crate::db::users::get_user(&self.pool, user_id)
            .await?
            .ok_or(AccessError::NotFound("Member not found"))?;

        if user.deleted_at.is_some() {
            return Err(AccessError::NotFound("Member not found"));
        }

        let roles = roles::list_user_roles(&self.pool, user_id).await?;

        MemberAccess::from_roles(user_id, roles)
    }

    /// Recheck the caller while holding the access lock through commit or rollback.
    pub async fn begin_authorized_transaction(
        &self,
        principal: &Principal,
    ) -> Result<(Transaction<'_>, Actor), AccessError> {
        let mut transaction = self.pool.begin().await?;
        roles::access::lock_access(&mut transaction).await?;
        let actor = self.reload_actor(&mut transaction, principal).await?;
        Ok((transaction, actor))
    }

    pub async fn begin_admin_transaction(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<(Transaction<'_>, Actor), AccessError> {
        let (transaction, actor) = self.begin_authorized_transaction(principal).await?;
        actor.require(Permission::AdminAccess)?;
        actor.require(permission)?;

        Ok((transaction, actor))
    }

    /// Administrative mutations call this after obtaining the shared access lock.
    pub async fn reload_actor(
        &self,
        transaction: &mut Transaction<'_>,
        principal: &Principal,
    ) -> Result<Actor, AccessError> {
        match *principal {
            Principal::User(user) => {
                let scope = roles::access::active_scope(transaction, user.user_id, user.session_id)
                    .await?
                    .ok_or(AccessError::Unauthorized)?;
                let roles = roles::list_user_roles(&mut **transaction, user.user_id).await?;
                Actor::from_token(user, roles, &scope)
            }
            Principal::PanelKey(id) => {
                let grant = panel_api_keys::get_active_panel_api_key(transaction, id)
                    .await?
                    .ok_or(AccessError::Unauthorized)?;
                Actor::from_panel_key(&grant)
            }
        }
    }
}

mod credentials;
mod management;

use super::{
    access::{self, AccessService, Actor, MemberAccess},
    auth::{AuthService, Error},
    ids::IdService,
    sessions::Principal,
};
use crate::{
    db::{
        self, Transaction, audit,
        auth::{
            admin::{self, Account},
            users::{self, DirectoryUser, User},
        },
    },
    permissions::Permission,
};
use serde::Serialize;
use sqlx::PgPool;

pub use self::management::{Create, MailResult, Update};

#[derive(Clone)]
pub struct UserService {
    pool: PgPool,
    ids: IdService,
    access: AccessService,
    auth: AuthService,
}

#[derive(Serialize)]
pub struct Details {
    #[serde(flatten)]
    account: Account,
    can_manage: bool,
    can_manage_roles: bool,
}

impl UserService {
    pub fn new(pool: PgPool, ids: IdService, access: AccessService, auth: AuthService) -> Self {
        Self {
            pool,
            ids,
            access,
            auth,
        }
    }

    pub async fn lookup(
        &self,
        query: &str,
        limit: i64,
        role_id: Option<i64>,
    ) -> Result<Vec<DirectoryUser>, Error> {
        Ok(users::directory(&self.pool, query, limit, role_id).await?)
    }

    pub async fn list(
        &self,
        before: Option<i64>,
        limit: i64,
        query: &str,
    ) -> Result<Vec<Account>, Error> {
        Ok(admin::accounts(&self.pool, before, limit, query, None).await?)
    }

    pub async fn get(&self, actor: &Actor, id: i64) -> Result<Details, Error> {
        let account = admin::accounts(&self.pool, None, 1, "", Some(id))
            .await?
            .pop()
            .ok_or(access::Error::NotFound("User not found"))?;
        let target = MemberAccess::from_roles(id, db::roles::for_member(&self.pool, id).await?)?;
        let below = actor.ensure_below(target.highest_position).is_ok();
        Ok(Details {
            can_manage: below
                && actor.ensure_grantable(&target.effective).is_ok()
                && actor
                    .ensure_instance_grantable(&target.granted_instances)
                    .is_ok(),
            can_manage_roles: account.acc_disabled_at.is_none()
                && (below || Some(id) == actor.principal.user_id()),
            account,
        })
    }

    // Acquire the same lock as role mutations before checking the live hierarchy.
    async fn target(
        &self,
        principal: &Principal,
        id: i64,
        permission: Permission,
    ) -> Result<(Transaction<'_>, User), Error> {
        let (mut tx, actor) = self
            .access
            .begin_admin_mutation(principal, permission)
            .await?;
        actor.require(Permission::UsersView)?;
        let user = users::lock(&mut tx, id)
            .await?
            .filter(|user| user.deleted_at.is_none())
            .ok_or(access::Error::NotFound("User not found"))?;
        let target = MemberAccess::from_roles(id, db::roles::for_member(&mut *tx, id).await?)?;
        actor.ensure_below(target.highest_position)?;
        actor.ensure_grantable(&target.effective)?;
        actor.ensure_instance_grantable(&target.granted_instances)?;
        Ok((tx, user))
    }

    async fn commit(
        &self,
        mut tx: Transaction<'_>,
        principal: &Principal,
        id: i64,
        action: &'static str,
    ) -> Result<(), Error> {
        audit::record(
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: principal.user_id(),
                target_user_id: Some(id),
                role_id: None,
                action,
                metadata: match principal.panel_key_id() {
                    Some(key_id) => serde_json::json!({"panel_api_key_id":key_id.to_string()}),
                    None => serde_json::json!({}),
                },
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

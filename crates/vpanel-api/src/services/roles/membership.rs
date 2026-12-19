use super::{Change, Error, Role, RoleService, ensure_manageable};
use crate::{
    db::{
        auth::users,
        roles::{self, membership},
    },
    permissions::{Permission, role::Kind},
    services::sessions::Principal,
};
use serde_json::json;

impl RoleService {
    pub async fn member_roles(&self, user_id: i64) -> Result<Vec<Role>, Error> {
        let user = users::by_id(&self.pool, user_id)
            .await?
            .ok_or(Error::NotFound("Member not found"))?;

        if user.deleted_at.is_some() {
            return Err(Error::NotFound("Member not found"));
        }

        roles::for_member(&self.pool, user_id)
            .await?
            .into_iter()
            .map(Role::try_from)
            .collect()
    }

    pub async fn members(
        &self,
        role_id: i64,
        before: Option<i64>,
        limit: i64,
        search: &str,
    ) -> Result<Vec<membership::Member>, Error> {
        let role = self.get(role_id).await?;

        if role.kind == Kind::Everyone {
            return Ok(membership::everyone(&self.pool, before, limit, search).await?);
        }

        Ok(membership::list(&self.pool, role_id, before, limit, search).await?)
    }

    pub async fn assign(
        &self,
        principal: &Principal,
        user_id: i64,
        role_id: i64,
    ) -> Result<(), Error> {
        self.change_membership(principal, user_id, role_id, true)
            .await
    }

    pub async fn revoke(
        &self,
        principal: &Principal,
        user_id: i64,
        role_id: i64,
    ) -> Result<(), Error> {
        self.change_membership(principal, user_id, role_id, false)
            .await
    }

    async fn change_membership(
        &self,
        principal: &Principal,
        user_id: i64,
        role_id: i64,
        assign: bool,
    ) -> Result<(), Error> {
        let permission = if assign {
            Permission::RolesAssign
        } else {
            Permission::RolesRevoke
        };
        let (mut transaction, actor) = self.begin_mutation(principal, permission).await?;

        let role = self.role_in(&mut transaction, role_id).await?;
        ensure_manageable(&actor, &role)?;

        let user = users::lock(&mut transaction, user_id)
            .await?
            .ok_or(Error::NotFound("Member not found"))?;

        if user.deleted_at.is_some() || user.acc_disabled_at.is_some() {
            return Err(Error::Forbidden(
                "Role assignments require an active account",
            ));
        }

        let target_roles = roles::for_member(&mut *transaction, user_id).await?;
        let highest_position = target_roles
            .iter()
            .map(|role| role.position)
            .min()
            .ok_or(Error::Uninitialized)?;
        // Self-management still requires the affected role to be below the actor.
        // Other members must also be below the actor in the hierarchy.
        if principal.session()?.user_id != user_id {
            actor.ensure_below(highest_position)?;
        }

        let changed = if assign {
            membership::assign(
                &mut transaction,
                user_id,
                role_id,
                Some(principal.session()?.user_id),
            )
            .await?
        } else {
            membership::revoke(&mut transaction, user_id, role_id).await?
        };

        if changed {
            let action = if assign {
                "member.role_assigned"
            } else {
                "member.role_revoked"
            };

            self.record(
                &mut transaction,
                Change {
                    actor_id: Some(principal.session()?.user_id),
                    target_user_id: Some(user_id),
                    role_id: Some(role_id),
                    action,
                    metadata: json!({}),
                },
            )
            .await?;
        }

        transaction.commit().await?;

        Ok(())
    }
}

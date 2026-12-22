use super::{AccessError, Role, RoleAuditEvent, RoleService};
use crate::{
    db::{
        roles::{self, membership},
        users,
    },
    permissions::{Permission, role::Kind},
    services::sessions::Principal,
};
use serde_json::json;

impl RoleService {
    pub async fn list_user_roles(&self, user_id: i64) -> Result<Vec<Role>, AccessError> {
        let user = users::get_user(&self.pool, user_id)
            .await?
            .ok_or(AccessError::NotFound("Member not found"))?;

        if user.deleted_at.is_some() {
            return Err(AccessError::NotFound("Member not found"));
        }

        roles::list_user_roles(&self.pool, user_id)
            .await?
            .into_iter()
            .map(Role::try_from)
            .collect()
    }

    pub async fn list_role_members(
        &self,
        role_id: i64,
        before: Option<i64>,
        limit: i64,
        search: &str,
    ) -> Result<Vec<membership::Member>, AccessError> {
        let role = self.get_role(role_id).await?;

        if role.kind == Kind::Everyone {
            return Ok(membership::list_everyone_members(&self.pool, before, limit, search).await?);
        }

        Ok(membership::list_role_members(&self.pool, role_id, before, limit, search).await?)
    }

    pub async fn assign_role(
        &self,
        principal: &Principal,
        user_id: i64,
        role_id: i64,
    ) -> Result<(), AccessError> {
        self.change_membership(principal, user_id, role_id, true)
            .await
    }

    pub async fn revoke_role(
        &self,
        principal: &Principal,
        user_id: i64,
        role_id: i64,
    ) -> Result<(), AccessError> {
        self.change_membership(principal, user_id, role_id, false)
            .await
    }

    async fn change_membership(
        &self,
        principal: &Principal,
        user_id: i64,
        role_id: i64,
        assign: bool,
    ) -> Result<(), AccessError> {
        let permission = if assign {
            Permission::RolesAssign
        } else {
            Permission::RolesRevoke
        };
        let (mut transaction, actor) = self
            .access
            .begin_admin_transaction(principal, permission)
            .await?;

        let role = self
            .get_role_in_transaction(&mut transaction, role_id)
            .await?;
        role.ensure_manageable(&actor)?;

        let user = users::lock_user(&mut transaction, user_id)
            .await?
            .ok_or(AccessError::NotFound("Member not found"))?;

        if user.deleted_at.is_some() || user.acc_disabled_at.is_some() {
            return Err(AccessError::Forbidden(
                "Role assignments require an active account",
            ));
        }

        let target_roles = roles::list_user_roles(&mut *transaction, user_id).await?;
        let highest_position = target_roles
            .iter()
            .map(|role| role.position)
            .min()
            .ok_or(AccessError::Uninitialized)?;
        // Self-management still requires the affected role to be below the actor.
        // Other members must also be below the actor in the hierarchy.
        if principal.session()?.user_id != user_id {
            actor.ensure_below(highest_position)?;
        }

        let changed = if assign {
            membership::assign_role(
                &mut transaction,
                user_id,
                role_id,
                Some(principal.session()?.user_id),
            )
            .await?
        } else {
            membership::revoke_role(&mut transaction, user_id, role_id).await?
        };

        if changed {
            let action = if assign {
                "member.role_assigned"
            } else {
                "member.role_revoked"
            };

            self.record_audit_event(
                &mut transaction,
                RoleAuditEvent {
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

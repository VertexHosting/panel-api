use super::{AccessError, RoleAuditEvent, RoleService};
use crate::{
    db::{
        Transaction,
        roles::{self, membership},
        users,
    },
    permissions::{Bitfield, Permission, workspaces},
};
use serde_json::json;

impl RoleService {
    pub async fn initialize_roles(&self) -> Result<(), AccessError> {
        let mut transaction = self.pool.begin().await?;
        roles::access::lock_access(&mut transaction).await?;

        let existing = roles::list_roles(&mut *transaction).await?;

        if !existing.is_empty() {
            let ordered = existing
                .iter()
                .enumerate()
                .all(|(index, role)| role.position == index as i32);
            let protected = existing.first().is_some_and(|role| role.kind == "owner")
                && existing.last().is_some_and(|role| role.kind == "everyone");

            if !ordered || !protected {
                return Err(AccessError::Uninitialized);
            }

            transaction.commit().await?;
            return Ok(());
        }

        // System roles are created together so the deferred layout constraint is satisfied.
        for (name, kind, position, permissions, instance_permissions) in [
            (
                "Owner",
                "owner",
                0,
                Bitfield::flag(Permission::Administrator),
                Bitfield::default(),
            ),
            (
                "@everyone",
                "everyone",
                1,
                Bitfield::everyone(),
                workspaces::defaults(),
            ),
        ] {
            roles::create_role(
                &mut transaction,
                roles::NewRole {
                    id: self.ids.next()?,
                    name,
                    description: None,
                    color_hex: None,
                    kind,
                    position,
                    permissions: &permissions.to_string(),
                    instance_permissions: &instance_permissions.to_string(),
                    created_by: None,
                },
            )
            .await?;
        }

        self.record_audit_event(
            &mut transaction,
            RoleAuditEvent {
                actor_id: None,
                target_user_id: None,
                role_id: None,
                action: "roles.initialized",
                metadata: json!({"source": "startup"}),
            },
        )
        .await?;

        transaction.commit().await?;

        tracing::info!("Owner and @everyone roles initialized");

        Ok(())
    }

    pub async fn bootstrap_owner(&self, email: &str) -> Result<i64, AccessError> {
        let email = normalized_email(email)?;
        let mut transaction = self.pool.begin().await?;
        roles::access::lock_access(&mut transaction).await?;

        let user = verified_user(&mut transaction, &email).await?;
        let owner = owner_role(&mut transaction).await?;
        let changed = membership::assign_role(&mut transaction, user.id, owner.id, None).await?;

        if changed {
            self.record_audit_event(
                &mut transaction,
                RoleAuditEvent {
                    actor_id: None,
                    target_user_id: Some(user.id),
                    role_id: Some(owner.id),
                    action: "owner.granted",
                    metadata: json!({"source": "local_cli"}),
                },
            )
            .await?;
        }

        transaction.commit().await?;

        Ok(user.id)
    }

    pub async fn transfer_owner(&self, from: &str, to: &str) -> Result<i64, AccessError> {
        let from = normalized_email(from)?;
        let to = normalized_email(to)?;

        if from == to {
            return Err(AccessError::Validation(
                "Choose two different accounts for ownership transfer",
            ));
        }

        let mut transaction = self.pool.begin().await?;
        roles::access::lock_access(&mut transaction).await?;

        let source = users::lock_user_by_email(&mut transaction, &from)
            .await?
            .ok_or(AccessError::NotFound("Source owner account not found"))?;
        let target = verified_user(&mut transaction, &to).await?;
        let owner = owner_role(&mut transaction).await?;

        if !roles::access::is_owner(&mut transaction, source.id).await? {
            return Err(AccessError::Validation(
                "The source account is not an owner",
            ));
        }

        membership::assign_role(&mut transaction, target.id, owner.id, None).await?;
        membership::revoke_role(&mut transaction, source.id, owner.id).await?;

        self.record_audit_event(&mut transaction, RoleAuditEvent {
            actor_id: None, target_user_id: Some(target.id), role_id: Some(owner.id),
            action: "owner.transferred",
            metadata: json!({"source": "local_cli", "previous_owner_id": source.id.to_string()}),
        }).await?;

        transaction.commit().await?;

        Ok(target.id)
    }
}

fn normalized_email(email: &str) -> Result<String, AccessError> {
    crate::security::email::normalize(email)
        .ok_or(AccessError::Validation("Provide a valid email address"))
}

async fn verified_user(
    transaction: &mut Transaction<'_>,
    email: &str,
) -> Result<users::User, AccessError> {
    let user =
        users::lock_user_by_email(transaction, email)
            .await?
            .ok_or(AccessError::NotFound(
                "Account not found; register and verify it first",
            ))?;

    if user.email_verified_at.is_none()
        || user.deleted_at.is_some()
        || user.acc_disabled_at.is_some()
    {
        return Err(AccessError::Validation(
            "The account must be verified and active",
        ));
    }

    Ok(user)
}

async fn owner_role(transaction: &mut Transaction<'_>) -> Result<roles::Role, AccessError> {
    roles::list_roles(&mut **transaction)
        .await?
        .into_iter()
        .find(|role| role.kind == "owner")
        .ok_or(AccessError::Uninitialized)
}

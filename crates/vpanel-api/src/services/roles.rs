mod bootstrap;
mod membership;
mod validation;

use crate::{
    db::{Transaction, audit, roles},
    permissions::{Bitfield, Permission, role::Kind},
    services::{
        access::{AccessService, Actor},
        ids::IdService,
        sessions::Principal,
    },
    types::patch::Patch,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;

pub use crate::services::access::AccessError;

const MAX_ROLES: usize = 1000;

struct RoleAuditEvent {
    actor_id: Option<i64>,
    target_user_id: Option<i64>,
    role_id: Option<i64>,
    action: &'static str,
    metadata: Value,
}

pub struct Role {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub kind: Kind,
    pub position: i32,
    pub permissions: Bitfield,
    pub instance_permissions: Bitfield,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct CreateRoleInput {
    pub name: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub permissions: Bitfield,
    pub instance_permissions: Bitfield,
    pub position: Option<i32>,
}

pub struct UpdateRoleInput {
    pub name: Option<String>,
    pub description: Patch<String>,
    pub color_hex: Patch<String>,
    pub permissions: Option<Bitfield>,
    pub instance_permissions: Option<Bitfield>,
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

    pub async fn list_roles(&self) -> Result<Vec<Role>, AccessError> {
        roles::list_roles(&self.pool)
            .await?
            .into_iter()
            .map(Role::try_from)
            .collect()
    }

    pub async fn get_role(&self, id: i64) -> Result<Role, AccessError> {
        let role = roles::get_role(&self.pool, id)
            .await?
            .ok_or(AccessError::NotFound("Role not found"))?;

        Role::try_from(role)
    }

    pub async fn create_role(
        &self,
        principal: &Principal,
        input: CreateRoleInput,
    ) -> Result<Role, AccessError> {
        // 1. Validate metadata and reject flags unknown to this API version.
        let name = validation::name(&input.name)?;
        let description = validation::description(input.description)?;
        let color = validation::color(input.color_hex)?;
        input.permissions.validate_known()?;

        // 2. Recheck grants and hierarchy under the shared mutation lock.
        let (mut transaction, actor) = self
            .access
            .begin_admin_transaction(principal, Permission::RolesCreate)
            .await?;
        actor.ensure_grantable(&input.permissions)?;
        actor.ensure_instance_grantable(&input.instance_permissions)?;

        let existing = roles::list_roles(&mut *transaction).await?;

        if existing.len() >= MAX_ROLES {
            return Err(AccessError::Validation(
                "The platform has reached its 1000-role limit",
            ));
        }

        let last = existing.len() as i32 - 1;
        let position = input.position.unwrap_or(last);

        if !(1..=last).contains(&position) {
            return Err(AccessError::Validation(
                "Insert custom roles between Owner and @everyone",
            ));
        }

        actor.ensure_below(position)?;

        // 3. Shift the suffix and insert the role atomically, without gaps.
        let id = self.ids.next()?;
        roles::make_role_space(&mut transaction, position).await?;
        roles::create_role(
            &mut transaction,
            roles::NewRole {
                id,
                name: &name,
                description: description.as_deref(),
                color_hex: color.as_deref(),
                kind: "custom",
                position,
                permissions: &input.permissions.to_string(),
                instance_permissions: &input.instance_permissions.to_string(),
                created_by: Some(principal.session()?.user_id),
            },
        )
        .await?;

        self.record_audit_event(
            &mut transaction,
            RoleAuditEvent {
                actor_id: Some(principal.session()?.user_id),
                target_user_id: None,
                role_id: Some(id),
                action: "role.created",
                metadata: json!({
                    "name": name,
                    "position": position,
                    "permissions": input.permissions,
                    "instance_permissions": input.instance_permissions,
                }),
            },
        )
        .await?;

        let role = self.get_role_in_transaction(&mut transaction, id).await?;
        transaction.commit().await?;

        Ok(role)
    }

    pub async fn update_role(
        &self,
        principal: &Principal,
        id: i64,
        input: UpdateRoleInput,
    ) -> Result<Role, AccessError> {
        let metadata_changed =
            input.name.is_some() || input.description.changed() || input.color_hex.changed();

        if !metadata_changed && input.permissions.is_none() && input.instance_permissions.is_none()
        {
            return Err(AccessError::Validation(
                "Provide at least one role field to update",
            ));
        }

        let permission = if metadata_changed {
            Permission::RolesUpdate
        } else {
            Permission::RolesUpdatePermissions
        };
        let (mut transaction, actor) = self
            .access
            .begin_admin_transaction(principal, permission)
            .await?;
        let role = self.get_role_in_transaction(&mut transaction, id).await?;

        // System identities and positions are immutable. Only owners can change
        // @everyone grants, and @everyone can never receive Administrator.
        match role.kind {
            Kind::Owner => return Err(AccessError::Forbidden("The Owner role is immutable")),
            Kind::Everyone if !actor.access.is_owner || metadata_changed => {
                return Err(AccessError::Forbidden(
                    "Only owners can edit @everyone permissions; its metadata is fixed",
                ));
            }
            Kind::Everyone => {}
            Kind::Custom => role.ensure_manageable(&actor)?,
        }

        let permissions = match input.permissions {
            Some(permissions) => {
                actor.require(Permission::RolesUpdatePermissions)?;
                permissions.validate_known()?;
                actor.ensure_grantable(&permissions)?;

                if role.kind == Kind::Everyone && permissions.contains(Permission::Administrator) {
                    return Err(AccessError::Forbidden(
                        "@everyone cannot receive Administrator",
                    ));
                }

                permissions
            }
            None => role.permissions.clone(),
        };

        let instance_permissions = match input.instance_permissions {
            Some(permissions) => {
                actor.require(Permission::RolesUpdatePermissions)?;
                actor.ensure_instance_grantable(&permissions)?;
                permissions
            }
            None => role.instance_permissions.clone(),
        };

        let name = match input.name {
            Some(name) => validation::name(&name)?,
            None => role.name.clone(),
        };

        let description =
            validation::description(input.description.resolve(role.description.clone()))?;
        let color = validation::color(input.color_hex.resolve(role.color_hex.clone()))?;

        roles::update_role(
            &mut transaction,
            id,
            roles::UpdateRole {
                name: &name,
                description: description.as_deref(),
                color_hex: color.as_deref(),
                permissions: &permissions.to_string(),
                instance_permissions: &instance_permissions.to_string(),
            },
        )
        .await?;

        self.record_audit_event(
            &mut transaction,
            RoleAuditEvent {
                actor_id: Some(principal.session()?.user_id),
                target_user_id: None,
                role_id: Some(id),
                action: "role.updated",
                metadata: json!({
                    "before": {
                        "name": role.name,
                        "description": role.description,
                        "color_hex": role.color_hex,
                        "permissions": role.permissions,
                        "instance_permissions": role.instance_permissions,
                    },
                    "after": {
                        "name": name,
                        "description": description,
                        "color_hex": color,
                        "permissions": permissions,
                        "instance_permissions": instance_permissions,
                    },
                }),
            },
        )
        .await?;

        let role = self.get_role_in_transaction(&mut transaction, id).await?;
        transaction.commit().await?;

        Ok(role)
    }

    pub async fn delete_role(&self, principal: &Principal, id: i64) -> Result<(), AccessError> {
        let (mut transaction, actor) = self
            .access
            .begin_admin_transaction(principal, Permission::RolesDelete)
            .await?;
        let role = self.get_role_in_transaction(&mut transaction, id).await?;
        role.ensure_manageable(&actor)?;

        roles::delete_role(&mut transaction, id, role.position).await?;

        self.record_audit_event(
            &mut transaction,
            RoleAuditEvent {
                actor_id: Some(principal.session()?.user_id),
                target_user_id: None,
                role_id: Some(id),
                action: "role.deleted",
                metadata: json!({
                    "name": role.name,
                    "position": role.position,
                    "permissions": role.permissions,
                    "instance_permissions": role.instance_permissions,
                }),
            },
        )
        .await?;

        transaction.commit().await?;

        Ok(())
    }

    pub async fn move_role(
        &self,
        principal: &Principal,
        id: i64,
        position: i32,
    ) -> Result<Role, AccessError> {
        let (mut transaction, actor) = self
            .access
            .begin_admin_transaction(principal, Permission::RolesReorder)
            .await?;
        let role = self.get_role_in_transaction(&mut transaction, id).await?;
        role.ensure_manageable(&actor)?;

        let count = roles::list_roles(&mut *transaction).await?.len() as i32;

        if !(1..count - 1).contains(&position) {
            return Err(AccessError::Validation(
                "Custom role positions must stay between Owner and @everyone",
            ));
        }

        actor.ensure_below(position)?;

        if position == role.position {
            transaction.commit().await?;
            return Ok(role);
        }

        roles::move_role(&mut transaction, id, role.position, position).await?;

        self.record_audit_event(
            &mut transaction,
            RoleAuditEvent {
                actor_id: Some(principal.session()?.user_id),
                target_user_id: None,
                role_id: Some(id),
                action: "role.moved",
                metadata: json!({"before": role.position, "after": position}),
            },
        )
        .await?;

        let role = self.get_role_in_transaction(&mut transaction, id).await?;
        transaction.commit().await?;

        Ok(role)
    }

    async fn get_role_in_transaction(
        &self,
        transaction: &mut Transaction<'_>,
        id: i64,
    ) -> Result<Role, AccessError> {
        let role = roles::get_role(&mut **transaction, id)
            .await?
            .ok_or(AccessError::NotFound("Role not found"))?;

        Role::try_from(role)
    }

    async fn record_audit_event(
        &self,
        transaction: &mut Transaction<'_>,
        change: RoleAuditEvent,
    ) -> Result<(), AccessError> {
        crate::services::audit::AuditService::record_audit_event(
            &self.ids,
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

impl Role {
    fn ensure_manageable(&self, actor: &Actor) -> Result<(), AccessError> {
        if self.kind != Kind::Custom {
            return Err(AccessError::Forbidden(
                "System roles cannot be managed through this operation",
            ));
        }

        actor.ensure_below(self.position)?;
        actor.ensure_grantable(&self.permissions)?;
        actor.ensure_instance_grantable(&self.instance_permissions)
    }
}

impl TryFrom<roles::Role> for Role {
    type Error = AccessError;

    fn try_from(role: roles::Role) -> Result<Self, AccessError> {
        let permissions = role
            .permissions
            .parse()
            .map_err(AccessError::StoredPermissions)?;
        let kind = Kind::parse(&role.kind).ok_or(AccessError::StoredRoleKind)?;

        Ok(Self {
            id: role.id,
            name: role.name,
            description: role.description,
            color_hex: role.color_hex,
            kind,
            position: role.position,
            permissions,
            instance_permissions: role
                .instance_permissions
                .parse()
                .map_err(AccessError::StoredPermissions)?,
            created_by: role.created_by,
            created_at: role.created_at,
            updated_at: role.updated_at,
        })
    }
}

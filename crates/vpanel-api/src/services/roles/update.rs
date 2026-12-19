use super::{Change, Error, Role, RoleService, ensure_manageable, validation};
use crate::{
    db::roles::mutations,
    permissions::{Bitfield, Permission, role::Kind},
    services::sessions::Principal,
    types::patch::Patch,
};
use serde_json::json;

pub struct Input {
    pub name: Option<String>,
    pub description: Patch<String>,
    pub color_hex: Patch<String>,
    pub permissions: Option<Bitfield>,
    pub instance_permissions: Option<Bitfield>,
}

impl RoleService {
    pub async fn update(
        &self,
        principal: &Principal,
        id: i64,
        input: Input,
    ) -> Result<Role, Error> {
        let metadata_changed =
            input.name.is_some() || input.description.changed() || input.color_hex.changed();

        if !metadata_changed && input.permissions.is_none() && input.instance_permissions.is_none()
        {
            return Err(Error::Validation(
                "Provide at least one role field to update",
            ));
        }

        let permission = if metadata_changed {
            Permission::RolesUpdate
        } else {
            Permission::RolesUpdatePermissions
        };
        let (mut transaction, actor) = self.begin_mutation(principal, permission).await?;
        let role = self.role_in(&mut transaction, id).await?;

        // System identities and positions are immutable. Only owners can change
        // @everyone grants, and @everyone can never receive Administrator.
        match role.kind {
            Kind::Owner => return Err(Error::Forbidden("The Owner role is immutable")),
            Kind::Everyone if !actor.access.is_owner || metadata_changed => {
                return Err(Error::Forbidden(
                    "Only owners can edit @everyone permissions; its metadata is fixed",
                ));
            }
            Kind::Everyone => {}
            Kind::Custom => ensure_manageable(&actor, &role)?,
        }

        let permissions = match input.permissions {
            Some(permissions) => {
                actor.require(Permission::RolesUpdatePermissions)?;
                permissions.validate_known()?;
                actor.ensure_grantable(&permissions)?;

                if role.kind == Kind::Everyone && permissions.contains(Permission::Administrator) {
                    return Err(Error::Forbidden("@everyone cannot receive Administrator"));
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

        mutations::update(
            &mut transaction,
            id,
            mutations::UpdateRole {
                name: &name,
                description: description.as_deref(),
                color_hex: color.as_deref(),
                permissions: &permissions.to_string(),
                instance_permissions: &instance_permissions.to_string(),
            },
        )
        .await?;

        self.record(
            &mut transaction,
            Change {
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

        let role = self.role_in(&mut transaction, id).await?;
        transaction.commit().await?;

        Ok(role)
    }

    pub async fn delete(&self, principal: &Principal, id: i64) -> Result<(), Error> {
        let (mut transaction, actor) = self
            .begin_mutation(principal, Permission::RolesDelete)
            .await?;
        let role = self.role_in(&mut transaction, id).await?;
        ensure_manageable(&actor, &role)?;

        mutations::delete(&mut transaction, id, role.position).await?;

        self.record(
            &mut transaction,
            Change {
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
}

use super::{Change, Error, MAX_ROLES, Role, RoleService, validation};
use crate::{
    db::roles::{self, mutations},
    permissions::{Bitfield, Permission},
    services::sessions::Principal,
};
use serde_json::json;

pub struct Input {
    pub name: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub permissions: Bitfield,
    pub instance_permissions: Bitfield,
    pub position: Option<i32>,
}

impl RoleService {
    pub async fn create(&self, principal: &Principal, input: Input) -> Result<Role, Error> {
        // 1. Validate metadata and reject flags unknown to this API version.
        let name = validation::name(&input.name)?;
        let description = validation::description(input.description)?;
        let color = validation::color(input.color_hex)?;
        input.permissions.validate_known()?;

        // 2. Recheck grants and hierarchy under the shared mutation lock.
        let (mut transaction, actor) = self
            .begin_mutation(principal, Permission::RolesCreate)
            .await?;
        actor.ensure_grantable(&input.permissions)?;
        actor.ensure_instance_grantable(&input.instance_permissions)?;

        let existing = roles::list(&mut *transaction).await?;

        if existing.len() >= MAX_ROLES {
            return Err(Error::Validation(
                "The platform has reached its 1000-role limit",
            ));
        }

        let last = existing.len() as i32 - 1;
        let position = input.position.unwrap_or(last);

        if !(1..=last).contains(&position) {
            return Err(Error::Validation(
                "Insert custom roles between Owner and @everyone",
            ));
        }

        actor.ensure_below(position)?;

        // 3. Shift the suffix and insert the role atomically, without gaps.
        let id = self.ids.next()?;
        mutations::make_space(&mut transaction, position).await?;
        mutations::create(
            &mut transaction,
            mutations::NewRole {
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

        self.record(
            &mut transaction,
            Change {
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

        let role = self.role_in(&mut transaction, id).await?;
        transaction.commit().await?;

        Ok(role)
    }
}

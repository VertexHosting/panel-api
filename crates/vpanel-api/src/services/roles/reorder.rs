use super::{Change, Error, Role, RoleService, ensure_manageable};
use crate::{
    db::roles::{self, mutations},
    permissions::Permission,
    services::sessions::Principal,
};
use serde_json::json;

impl RoleService {
    pub async fn move_role(
        &self,
        principal: &Principal,
        id: i64,
        position: i32,
    ) -> Result<Role, Error> {
        let (mut transaction, actor) = self
            .begin_mutation(principal, Permission::RolesReorder)
            .await?;
        let role = self.role_in(&mut transaction, id).await?;
        ensure_manageable(&actor, &role)?;

        let count = roles::list(&mut *transaction).await?.len() as i32;

        if !(1..count - 1).contains(&position) {
            return Err(Error::Validation(
                "Custom role positions must stay between Owner and @everyone",
            ));
        }

        actor.ensure_below(position)?;

        if position == role.position {
            transaction.commit().await?;
            return Ok(role);
        }

        mutations::move_role(&mut transaction, id, role.position, position).await?;

        self.record(
            &mut transaction,
            Change {
                actor_id: Some(principal.session()?.user_id),
                target_user_id: None,
                role_id: Some(id),
                action: "role.moved",
                metadata: json!({"before": role.position, "after": position}),
            },
        )
        .await?;

        let role = self.role_in(&mut transaction, id).await?;
        transaction.commit().await?;

        Ok(role)
    }
}

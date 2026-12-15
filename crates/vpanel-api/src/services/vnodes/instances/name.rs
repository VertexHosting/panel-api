use super::{Scope, VNodeService, authorize};
use crate::{
    db::instances,
    permissions::Permission,
    services::{
        access::Actor,
        context::{Change, Error},
    },
};
use serde_json::json;

pub(super) fn validate(input: &str) -> Result<&str, Error> {
    let name = input.trim();

    if !(1..=100).contains(&name.chars().count()) || input.chars().any(char::is_control) {
        return Err(Error::Validation(
            "Use 1–100 characters on one line for the instance name",
        ));
    }

    Ok(name)
}

impl VNodeService {
    pub async fn rename_instance(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        input: &str,
    ) -> Result<(), Error> {
        let name = validate(input)?;
        let (mut tx, actor) = self.context.authorized(&actor.principal).await?;
        let viewer = scope.viewer(&actor)?;
        let row = instances::get(&mut *tx, id, viewer)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;

        authorize(&actor, scope, &row, Permission::InstancesRename)?;
        if row.name == name {
            return Ok(());
        }

        if !instances::rename(&mut tx, id, name).await? {
            return Err(Error::NotFound("Instance not found"));
        }

        let event = Change {
            actor_id: actor.principal.user_id,
            resource: "instance",
            resource_id: id,
            action: "instance.renamed",
            details: json!({"old_name": row.name, "new_name": name}),
        };
        self.context.record(&mut tx, event).await?;
        tx.commit().await?;

        Ok(())
    }
}

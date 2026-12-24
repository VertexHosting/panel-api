use super::{InstanceScope, InstanceService};
use crate::{
    db::instances,
    permissions::Permission,
    services::{
        access::Actor,
        context::{AuditEvent, ServiceError},
    },
};
use serde_json::json;

impl InstanceService {
    pub async fn rename_instance(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        input: &str,
    ) -> Result<(), ServiceError> {
        let name = validate_instance_name(input)?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let viewer = scope.viewer(&actor)?;
        let row = instances::get_instance(&mut *tx, id, viewer)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;

        scope.require_instance_permission(&actor, &row, Permission::InstancesRename)?;
        if row.name == name {
            return Ok(());
        }

        if !instances::rename_instance(&mut tx, id, name).await? {
            return Err(ServiceError::NotFound("Instance not found"));
        }

        let event = AuditEvent {
            actor: actor.principal,
            resource: "instance",
            resource_id: id,
            action: "instance.renamed",
            details: json!({"old_name": row.name, "new_name": name, "vnode_id": row.vnode_id.to_string()}),
        };
        self.context.record_audit_event(&mut tx, event).await?;
        tx.commit().await?;

        Ok(())
    }
}

pub(super) fn validate_instance_name(input: &str) -> Result<&str, ServiceError> {
    let name = input.trim();

    if !(1..=100).contains(&name.chars().count()) || input.chars().any(char::is_control) {
        return Err(ServiceError::Validation(
            "Use 1–100 characters on one line for the instance name",
        ));
    }

    Ok(name)
}

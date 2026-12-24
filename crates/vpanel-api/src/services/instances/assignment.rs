use super::{InstanceScope, InstanceService};
use crate::{
    db::{instances, workspaces},
    permissions::Permission,
    services::{
        access::{self, Actor},
        context::{AuditEvent, ServiceError},
    },
};
use serde_json::json;

pub enum Assignment {
    User(i64),
    Workspace(i64),
    Unassigned,
}

impl InstanceService {
    pub async fn assign_instance(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        target: Assignment,
    ) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let viewer = scope.viewer(&actor)?;
        let row = instances::get_instance(&mut *tx, id, viewer)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        scope.check_suspension(&row)?;

        let (owner, workspace) = match target {
            Assignment::User(id) => (Some(id), None),
            Assignment::Workspace(id) => (None, Some(id)),
            Assignment::Unassigned => (None, None),
        };

        if scope == InstanceScope::Admin {
            actor.require(Permission::InstancesAssign)?;
        } else {
            let user = actor.principal.session()?.user_id;
            // Moving is ownership management, never implied by guest root access.
            if row.owner_id != Some(user) && row.workspace_owner != Some(user) {
                return Err(access::AccessError::Forbidden(
                    "Only the owner can move this instance",
                )
                .into());
            }
            if let Some(destination) = workspace {
                let owned = workspaces::list_workspaces(&mut *tx, user, Some(destination))
                    .await?
                    .into_iter()
                    .any(|w| w.owner_id == user);
                if !owned {
                    return Err(ServiceError::NotFound("Choose a workspace you own"));
                }
            } else if owner != Some(user) {
                return Err(access::AccessError::Forbidden(
                    "You can only move an instance back to yourself",
                )
                .into());
            }
        }
        if row.workspace_id == workspace && row.owner_id == owner {
            return Ok(());
        }
        if !instances::assign_instance(&mut tx, id, owner, workspace).await? {
            return Err(ServiceError::Validation(
                "Choose a verified, active user or workspace",
            ));
        }

        let event = AuditEvent {
            actor: actor.principal,
            resource: "instance",
            resource_id: id,
            action: "instance.assignment_changed",
            details: json!({
                "vnode_id":row.vnode_id.to_string(),
                "previous":row.owner_id.map(|x|x.to_string()),
                "previous_workspace":row.workspace_id.map(|x|x.to_string()),
                "owner":owner.map(|x|x.to_string()),
                "workspace":workspace.map(|x|x.to_string()),
            }),
        };
        self.context.record_audit_event(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

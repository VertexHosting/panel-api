use super::{Scope, VNodeService};
use crate::{
    db::{instances, workspaces},
    permissions::Permission,
    services::{
        access::{self, Actor},
        context::{Change, Error},
    },
};
use serde_json::json;

pub enum Assignment {
    User(i64),
    Workspace(i64),
    Unassigned,
}

impl VNodeService {
    pub async fn assign_instance(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        target: Assignment,
    ) -> Result<(), Error> {
        let (mut tx, actor) = self.context.authorized(&actor.principal).await?;
        let viewer = scope.viewer(&actor)?;
        let row = instances::get(&mut *tx, id, viewer)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;
        scope.check_suspension(&row)?;

        let (owner, workspace) = match target {
            Assignment::User(id) => (Some(id), None),
            Assignment::Workspace(id) => (None, Some(id)),
            Assignment::Unassigned => (None, None),
        };

        if scope == Scope::Admin {
            actor.require(Permission::InstancesAssign)?;
        } else {
            let user = actor.principal.session()?.user_id;
            // Moving is ownership management, never implied by guest root access.
            if row.owner_id != Some(user) && row.workspace_owner != Some(user) {
                return Err(
                    access::Error::Forbidden("Only the owner can move this instance").into(),
                );
            }
            if let Some(destination) = workspace {
                let owned = workspaces::visible(&mut *tx, user, Some(destination))
                    .await?
                    .into_iter()
                    .any(|w| w.owner_id == user);
                if !owned {
                    return Err(Error::NotFound("Choose a workspace you own"));
                }
            } else if owner != Some(user) {
                return Err(access::Error::Forbidden(
                    "You can only move an instance back to yourself",
                )
                .into());
            }
        }
        if row.workspace_id == workspace && row.owner_id == owner {
            return Ok(());
        }
        if !instances::assign(&mut tx, id, owner, workspace).await? {
            return Err(Error::Validation(
                "Choose a verified, active user or workspace",
            ));
        }

        let event = Change {
            actor: actor.principal,
            resource: "instance",
            resource_id: id,
            action: "instance.assignment_changed",
            details: json!({
                "previous":row.owner_id.map(|x|x.to_string()),
                "previous_workspace":row.workspace_id.map(|x|x.to_string()),
                "owner":owner.map(|x|x.to_string()),
                "workspace":workspace.map(|x|x.to_string()),
            }),
        };
        self.context.record(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

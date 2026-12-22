use super::{Workspace, WorkspaceService, grants, members, parse};
use crate::{
    db::{Transaction, instances},
    permissions::{Bitfield, Permission},
    services::{access, context::ServiceError, sessions::Principal},
};
use serde_json::json;

impl Workspace {
    // Managers may delegate only grants they consistently hold, including
    // restrictions on individual instances. Never edit your own grants.
    pub(super) async fn delegation_limit(
        &self,
        tx: &mut Transaction<'_>,
        workspace: i64,
        user: i64,
    ) -> Result<Bitfield, ServiceError> {
        let mut limit = self.permissions.clone();
        if !self.is_owner {
            for item in members::list_instance_overrides(&mut **tx, workspace, user).await? {
                let denied = parse(&item.denied)?;
                limit.exclude(&denied);
            }
            let guest = grants::effective(&limit, &Bitfield::default(), &Bitfield::default());
            limit.exclude(&grants::guest());
            limit.include(&guest);
        }
        Ok(limit)
    }

    async fn check_member_delegation(
        &self,
        tx: &mut Transaction<'_>,
        workspace: i64,
        actor: i64,
        user: i64,
        pending: bool,
    ) -> Result<Bitfield, ServiceError> {
        if actor == user {
            return Err(
                access::AccessError::Forbidden("You cannot change your own permissions").into(),
            );
        }
        let stored = members::get_workspace_permissions(tx, workspace, user, pending)
            .await?
            .ok_or(ServiceError::NotFound("Member or invitation not found"))?;
        let mut current = parse(&stored)?;
        let limit = self.delegation_limit(tx, workspace, actor).await?;
        if !self.is_owner {
            for item in members::list_instance_overrides(&mut **tx, workspace, user).await? {
                current.include(&parse(&item.allowed)?);
            }
            ensure_subset(&limit, &current)?;
        }
        Ok(limit)
    }
}

impl WorkspaceService {
    pub async fn list_workspace_invitations(
        &self,
        user: i64,
    ) -> Result<Vec<members::Invitation>, ServiceError> {
        Ok(members::list_workspace_invitations(self.context.pool(), user).await?)
    }

    pub async fn invite_workspace_member(
        &self,
        principal: &Principal,
        id: i64,
        identifier: &str,
        permissions: Bitfield,
    ) -> Result<(), ServiceError> {
        let identifier = identifier
            .trim()
            .strip_prefix('@')
            .unwrap_or(identifier.trim());
        if !(2..=254).contains(&identifier.len()) {
            return Err(ServiceError::Validation(
                "Enter a username or email address",
            ));
        }
        grants::validate(&permissions)?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        workspace.require(grants::INVITE)?;
        ensure_subset(
            &workspace
                .delegation_limit(&mut tx, id, principal.session()?.user_id)
                .await?,
            &permissions,
        )?;
        let user = members::find_workspace_invitee(&mut tx, identifier)
            .await?
            .ok_or(ServiceError::NotFound(
                "No active, verified account matches that username or email",
            ))?;
        if workspace.owner_id == user
            || !members::invite_workspace_member(
                &mut tx,
                id,
                self.context.next_id()?,
                user,
                principal.session()?.user_id,
                &permissions.to_string(),
            )
            .await?
        {
            return Err(ServiceError::Conflict(
                "That user is already a member or has a pending invitation",
            ));
        }
        self.commit_workspace_change(
            tx,
            principal,
            id,
            "workspace.invited",
            json!({"user_id": user.to_string(), "permissions": permissions}),
        )
        .await
    }

    pub async fn respond_to_workspace_invitation(
        &self,
        principal: &Principal,
        invitation: i64,
        accept: bool,
    ) -> Result<i64, ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        if accept {
            actor.require(Permission::WorkspacesJoin)?;
        }
        let workspace = members::respond_to_workspace_invitation(
            &mut tx,
            principal.session()?.user_id,
            invitation,
            accept,
        )
        .await?
        .ok_or(ServiceError::NotFound(
            "This invitation is unavailable or expired",
        ))?;
        let action = if accept {
            "workspace.joined"
        } else {
            "workspace.declined"
        };
        self.commit_workspace_change(
            tx,
            principal,
            workspace,
            action,
            json!({"invitation_id": invitation.to_string()}),
        )
        .await?;
        Ok(workspace)
    }

    pub async fn update_workspace_member(
        &self,
        principal: &Principal,
        id: i64,
        user: i64,
        permissions: Bitfield,
    ) -> Result<(), ServiceError> {
        grants::validate(&permissions)?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        workspace.require(grants::EDIT_GRANTS)?;
        let limit = workspace
            .check_member_delegation(&mut tx, id, principal.session()?.user_id, user, false)
            .await?;
        ensure_subset(&limit, &permissions)?;
        members::set_workspace_permissions(&mut tx, id, user, &permissions.to_string()).await?;
        members::cancel_sent_invitations(&mut tx, id, user).await?;
        self.commit_workspace_change(
            tx,
            principal,
            id,
            "workspace.permissions_updated",
            json!({"user_id": user.to_string(), "permissions": permissions}),
        )
        .await
    }

    pub async fn remove_workspace_member(
        &self,
        principal: &Principal,
        id: i64,
        user: i64,
        pending: bool,
    ) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        let action = if user == principal.session()?.user_id && !pending {
            if workspace.is_owner {
                return Err(ServiceError::Conflict("The owner cannot leave a workspace"));
            }
            "workspace.left"
        } else {
            workspace.require(if pending {
                grants::INVITE
            } else {
                grants::REMOVE
            })?;
            workspace
                .check_member_delegation(&mut tx, id, principal.session()?.user_id, user, pending)
                .await?;
            if pending {
                "workspace.invitation_revoked"
            } else {
                "workspace.member_removed"
            }
        };
        members::remove_workspace_member(&mut tx, id, user).await?;
        self.commit_workspace_change(
            tx,
            principal,
            id,
            action,
            json!({"user_id": user.to_string()}),
        )
        .await
    }

    pub async fn update_instance_permissions(
        &self,
        principal: &Principal,
        id: i64,
        user: i64,
        instance: i64,
        allowed: Bitfield,
        denied: Bitfield,
    ) -> Result<(), ServiceError> {
        let guest = grants::guest();
        if !guest.contains_all(&allowed)
            || !guest.contains_all(&denied)
            || allowed.intersects(&denied)
        {
            return Err(ServiceError::Validation(
                "Choose one state per guest permission",
            ));
        }
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        workspace.require(grants::OVERRIDES)?;
        if !actor
            .access
            .effective_instances
            .contains(Permission::InstancesView)
        {
            return Err(access::AccessError::Forbidden("Missing instance visibility").into());
        }
        let limit = workspace
            .check_member_delegation(&mut tx, id, principal.session()?.user_id, user, false)
            .await?;
        ensure_subset(&limit, &allowed)?;
        ensure_subset(&limit, &denied)?;
        let row = instances::get_instance(
            &mut *tx,
            instance,
            instances::Viewer::Workspace(principal.session()?.user_id),
        )
        .await?;
        if !row.is_some_and(|r| r.workspace_id == Some(id)) {
            return Err(ServiceError::NotFound(
                "Instance not found in this workspace",
            ));
        }
        members::set_instance_override(
            &mut tx,
            id,
            user,
            instance,
            &allowed.to_string(),
            &denied.to_string(),
        )
        .await?;
        members::cancel_sent_invitations(&mut tx, id, user).await?;
        let details = json!({
            "user_id": user.to_string(),
            "instance_id": instance.to_string(),
            "allowed": allowed,
            "denied": denied,
        });
        self.commit_workspace_change(tx, principal, id, "workspace.override_updated", details)
            .await
    }
}

fn ensure_subset(limit: &Bitfield, requested: &Bitfield) -> Result<(), ServiceError> {
    if !limit.contains_all(requested) {
        return Err(access::AccessError::Forbidden(
            "You cannot manage permissions you do not have across this workspace",
        )
        .into());
    }
    Ok(())
}

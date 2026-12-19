use super::{Workspace, WorkspaceService, grants, members, parse};
use crate::{
    db::{Transaction, instances},
    permissions::{Bitfield, Permission},
    services::{access, context::Error, sessions::Principal},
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
    ) -> Result<Bitfield, Error> {
        let mut limit = self.permissions.clone();
        if !self.is_owner {
            for item in members::overrides(&mut **tx, workspace, user).await? {
                let denied = parse(&item.denied)?;
                limit.exclude(&denied);
            }
            let guest = grants::effective(&limit, &Bitfield::default(), &Bitfield::default());
            limit.exclude(&grants::guest());
            limit.include(&guest);
        }
        Ok(limit)
    }

    async fn target(
        &self,
        tx: &mut Transaction<'_>,
        workspace: i64,
        actor: i64,
        user: i64,
        pending: bool,
    ) -> Result<Bitfield, Error> {
        if actor == user {
            return Err(access::Error::Forbidden("You cannot change your own permissions").into());
        }
        let stored = members::grants(tx, workspace, user, pending)
            .await?
            .ok_or(Error::NotFound("Member or invitation not found"))?;
        let mut current = parse(&stored)?;
        let limit = self.delegation_limit(tx, workspace, actor).await?;
        if !self.is_owner {
            for item in members::overrides(&mut **tx, workspace, user).await? {
                current.include(&parse(&item.allowed)?);
            }
            ensure_subset(&limit, &current)?;
        }
        Ok(limit)
    }
}

fn ensure_subset(limit: &Bitfield, requested: &Bitfield) -> Result<(), Error> {
    if !limit.contains_all(requested) {
        return Err(access::Error::Forbidden(
            "You cannot manage permissions you do not have across this workspace",
        )
        .into());
    }
    Ok(())
}

impl WorkspaceService {
    pub async fn invitations(&self, user: i64) -> Result<Vec<members::Invitation>, Error> {
        Ok(members::invitations(self.context.pool(), user).await?)
    }

    pub async fn invite(
        &self,
        p: &Principal,
        id: i64,
        identifier: &str,
        permissions: Bitfield,
    ) -> Result<(), Error> {
        let identifier = identifier
            .trim()
            .strip_prefix('@')
            .unwrap_or(identifier.trim());
        if !(2..=254).contains(&identifier.len()) {
            return Err(Error::Validation("Enter a username or email address"));
        }
        grants::validate(&permissions)?;
        let (mut tx, actor) = self.context.authorized(p).await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        workspace.require(grants::INVITE)?;
        ensure_subset(
            &workspace
                .delegation_limit(&mut tx, id, p.session()?.user_id)
                .await?,
            &permissions,
        )?;
        let user = members::resolve(&mut tx, identifier)
            .await?
            .ok_or(Error::NotFound(
                "No active, verified account matches that username or email",
            ))?;
        if workspace.owner_id == user
            || !members::invite(
                &mut tx,
                id,
                self.context.next_id()?,
                user,
                p.session()?.user_id,
                &permissions.to_string(),
            )
            .await?
        {
            return Err(Error::Conflict(
                "That user is already a member or has a pending invitation",
            ));
        }
        self.finish(
            tx,
            p,
            id,
            "workspace.invited",
            json!({"user_id": user.to_string(), "permissions": permissions}),
        )
        .await
    }

    pub async fn respond(
        &self,
        p: &Principal,
        invitation: i64,
        accept: bool,
    ) -> Result<i64, Error> {
        let (mut tx, actor) = self.context.authorized(p).await?;
        if accept {
            actor.require(Permission::WorkspacesJoin)?;
        }
        let workspace = members::respond(&mut tx, p.session()?.user_id, invitation, accept)
            .await?
            .ok_or(Error::NotFound("This invitation is unavailable or expired"))?;
        let action = if accept {
            "workspace.joined"
        } else {
            "workspace.declined"
        };
        self.finish(
            tx,
            p,
            workspace,
            action,
            json!({"invitation_id": invitation.to_string()}),
        )
        .await?;
        Ok(workspace)
    }

    pub async fn edit(
        &self,
        p: &Principal,
        id: i64,
        user: i64,
        permissions: Bitfield,
    ) -> Result<(), Error> {
        grants::validate(&permissions)?;
        let (mut tx, actor) = self.context.authorized(p).await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        workspace.require(grants::EDIT_GRANTS)?;
        let limit = workspace
            .target(&mut tx, id, p.session()?.user_id, user, false)
            .await?;
        ensure_subset(&limit, &permissions)?;
        members::set_permissions(&mut tx, id, user, &permissions.to_string()).await?;
        members::cancel_sent(&mut tx, id, user).await?;
        self.finish(
            tx,
            p,
            id,
            "workspace.permissions_updated",
            json!({"user_id": user.to_string(), "permissions": permissions}),
        )
        .await
    }

    pub async fn remove(
        &self,
        p: &Principal,
        id: i64,
        user: i64,
        pending: bool,
    ) -> Result<(), Error> {
        let (mut tx, actor) = self.context.authorized(p).await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        let action = if user == p.session()?.user_id && !pending {
            if workspace.is_owner {
                return Err(Error::Conflict("The owner cannot leave a workspace"));
            }
            "workspace.left"
        } else {
            workspace.require(if pending {
                grants::INVITE
            } else {
                grants::REMOVE
            })?;
            workspace
                .target(&mut tx, id, p.session()?.user_id, user, pending)
                .await?;
            if pending {
                "workspace.invitation_revoked"
            } else {
                "workspace.member_removed"
            }
        };
        members::remove(&mut tx, id, user).await?;
        self.finish(tx, p, id, action, json!({"user_id": user.to_string()}))
            .await
    }

    pub async fn override_guest(
        &self,
        p: &Principal,
        id: i64,
        user: i64,
        instance: i64,
        allowed: Bitfield,
        denied: Bitfield,
    ) -> Result<(), Error> {
        let guest = grants::guest();
        if !guest.contains_all(&allowed)
            || !guest.contains_all(&denied)
            || allowed.intersects(&denied)
        {
            return Err(Error::Validation("Choose one state per guest permission"));
        }
        let (mut tx, actor) = self.context.authorized(p).await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        workspace.require(grants::OVERRIDES)?;
        if !actor
            .access
            .effective_instances
            .contains(Permission::InstancesView)
        {
            return Err(access::Error::Forbidden("Missing instance visibility").into());
        }
        let limit = workspace
            .target(&mut tx, id, p.session()?.user_id, user, false)
            .await?;
        ensure_subset(&limit, &allowed)?;
        ensure_subset(&limit, &denied)?;
        let row = instances::get(
            &mut *tx,
            instance,
            instances::Viewer::Workspace(p.session()?.user_id),
        )
        .await?;
        if !row.is_some_and(|r| r.workspace_id == Some(id)) {
            return Err(Error::NotFound("Instance not found in this workspace"));
        }
        members::set_override(
            &mut tx,
            id,
            user,
            instance,
            &allowed.to_string(),
            &denied.to_string(),
        )
        .await?;
        members::cancel_sent(&mut tx, id, user).await?;
        let details = json!({
            "user_id": user.to_string(),
            "instance_id": instance.to_string(),
            "allowed": allowed,
            "denied": denied,
        });
        self.finish(tx, p, id, "workspace.override_updated", details)
            .await
    }
}

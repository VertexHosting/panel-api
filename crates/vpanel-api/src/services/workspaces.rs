mod membership;

use crate::{
    db::{
        Transaction,
        workspaces::{self, members},
    },
    permissions::{Bitfield, Permission, workspaces as grants},
    services::{
        access::{self, Actor},
        context::{AuditEvent, ServiceContext, ServiceError},
        sessions::Principal,
    },
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Serialize)]
pub struct Workspace {
    id: String,
    name: String,
    owner: String,
    owner_name: String,
    created_at: DateTime<Utc>,
    #[serde(skip)]
    owner_id: i64,
    is_owner: bool,
    permissions: Bitfield,
}

#[derive(Serialize)]
pub struct WorkspaceDetails {
    workspace: Workspace,
    grantable: Bitfield,
    members: Vec<members::Member>,
    overrides: Vec<members::Override>,
}

#[derive(Clone)]
pub struct WorkspaceService {
    context: ServiceContext,
}

impl Workspace {
    fn new(row: workspaces::Workspace, actor: &Actor) -> Result<Self, ServiceError> {
        let user = actor.principal.session()?.user_id;
        let is_owner = row.owner_id == user;
        // Instance restrictions never remove membership-management capabilities.
        let mut permissions = grants::management();
        permissions.include(&actor.access.effective_instances);
        if !is_owner {
            let membership = parse(
                row.permissions
                    .as_deref()
                    .ok_or(ServiceError::NotFound("Workspace not found"))?,
            )?;
            permissions.intersect(&membership);
        }
        Ok(Self {
            id: row.id.to_string(),
            name: row.name,
            owner: row.owner,
            owner_name: row.owner_name,
            created_at: row.created_at,
            owner_id: row.owner_id,
            is_owner,
            permissions,
        })
    }

    fn require(&self, bit: u16) -> Result<(), ServiceError> {
        if self.permissions.contains_bit(bit) {
            Ok(())
        } else {
            Err(access::AccessError::Forbidden("Missing workspace permission").into())
        }
    }
}

impl WorkspaceService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list_workspaces(&self, actor: &Actor) -> Result<Vec<Workspace>, ServiceError> {
        workspaces::list_workspaces(
            self.context.pool(),
            actor.principal.session()?.user_id,
            None,
        )
        .await?
        .into_iter()
        .map(|w| Workspace::new(w, actor))
        .collect()
    }

    pub async fn search_workspaces(
        &self,
        query: &str,
    ) -> Result<Vec<workspaces::Destination>, ServiceError> {
        let q = query.trim().trim_start_matches('@');
        if !(2..=100).contains(&q.chars().count()) {
            return Err(ServiceError::Validation(
                "Search by workspace name, ID, owner name or username",
            ));
        }
        Ok(workspaces::search_workspaces(self.context.pool(), q).await?)
    }

    pub async fn get_workspace(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<WorkspaceDetails, ServiceError> {
        let user = actor.principal.session()?.user_id;
        let mut tx = self.context.pool().begin().await?;
        let workspace = Self::workspace(&mut tx, actor, id).await?;
        let mut details = WorkspaceDetails {
            grantable: workspace.delegation_limit(&mut tx, id, user).await?,
            workspace,
            members: Vec::new(),
            overrides: Vec::new(),
        };
        let permissions = &details.workspace.permissions;
        if permissions.contains_bit(grants::MEMBERS) {
            details.members = members::list_workspace_members(&mut *tx, id).await?;
            if !permissions.contains_bit(grants::INVITE) {
                details.members.retain(|m| m.accepted_at.is_some());
            }
        }
        if permissions.contains_bit(grants::OVERRIDES)
            && actor
                .access
                .effective_instances
                .contains(Permission::InstancesView)
        {
            // Only expose exceptions for instances visible to the editor.
            details.overrides = members::list_visible_overrides(&mut tx, id, user).await?;
        }
        tx.commit().await?;
        Ok(details)
    }

    pub async fn create_workspace(
        &self,
        principal: &Principal,
        input: &str,
    ) -> Result<Workspace, ServiceError> {
        let name = name(input)?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        actor.require(Permission::WorkspacesCreate)?;
        let id = self.context.next_id()?;
        workspaces::create_workspace(&mut tx, id, principal.session()?.user_id, name).await?;
        let workspace = Self::workspace(&mut tx, &actor, id).await?;
        self.commit_workspace_change(tx, principal, id, "workspace.created", json!({}))
            .await?;
        Ok(workspace)
    }

    pub async fn rename_workspace(
        &self,
        principal: &Principal,
        id: i64,
        input: &str,
    ) -> Result<(), ServiceError> {
        let name = name(input)?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        Self::workspace(&mut tx, &actor, id)
            .await?
            .require(grants::RENAME)?;
        workspaces::rename_workspace(&mut tx, id, name).await?;
        self.commit_workspace_change(tx, principal, id, "workspace.renamed", json!({}))
            .await
    }

    pub async fn delete_workspace(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(principal)
            .await?;
        if !Self::workspace(&mut tx, &actor, id).await?.is_owner {
            return Err(
                access::AccessError::Forbidden("Only the owner can delete a workspace").into(),
            );
        }
        if !workspaces::delete_workspace(&mut tx, id).await? {
            return Err(ServiceError::Conflict(
                "Move all instances out of this workspace before deleting it",
            ));
        }
        self.commit_workspace_change(tx, principal, id, "workspace.deleted", json!({}))
            .await
    }

    async fn workspace(
        tx: &mut Transaction<'_>,
        actor: &Actor,
        id: i64,
    ) -> Result<Workspace, ServiceError> {
        let row =
            workspaces::list_workspaces(&mut **tx, actor.principal.session()?.user_id, Some(id))
                .await?
                .into_iter()
                .next()
                .ok_or(ServiceError::NotFound("Workspace not found"))?;
        Workspace::new(row, actor)
    }

    async fn commit_workspace_change(
        &self,
        mut tx: Transaction<'_>,
        principal: &Principal,
        id: i64,
        action: &'static str,
        details: Value,
    ) -> Result<(), ServiceError> {
        let change = AuditEvent {
            actor: *principal,
            resource: "workspace",
            resource_id: id,
            action,
            details,
        };
        self.context.record_audit_event(&mut tx, change).await?;
        tx.commit().await?;
        Ok(())
    }
}

fn name(input: &str) -> Result<&str, ServiceError> {
    let value = input.trim();
    if !(1..=100).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(ServiceError::Validation(
            "Use a workspace name between 1 and 100 characters",
        ));
    }
    Ok(value)
}

fn parse(value: &str) -> Result<Bitfield, ServiceError> {
    Ok(value
        .parse()
        .map_err(access::AccessError::StoredPermissions)?)
}

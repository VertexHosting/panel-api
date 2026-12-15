mod membership;

use crate::{
    db::{
        Transaction,
        workspaces::{self, members},
    },
    permissions::{Bitfield, Permission, workspaces as grants},
    services::{
        access,
        inventory::{Change, Error, InventoryService},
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
pub struct Details {
    workspace: Workspace,
    grantable: Bitfield,
    members: Vec<members::Member>,
    overrides: Vec<members::Override>,
}

#[derive(Clone)]
pub struct WorkspaceService {
    inventory: InventoryService,
}

fn name(input: &str) -> Result<&str, Error> {
    let value = input.trim();
    if !(1..=100).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(Error::Validation(
            "Use a workspace name between 1 and 100 characters",
        ));
    }
    Ok(value)
}

fn parse(value: &str) -> Result<Bitfield, Error> {
    Ok(value.parse().map_err(access::Error::StoredPermissions)?)
}

impl Workspace {
    fn new(row: workspaces::Workspace, user: i64) -> Result<Self, Error> {
        let is_owner = row.owner_id == user;
        let permissions = if is_owner {
            grants::all()
        } else {
            parse(
                row.permissions
                    .as_deref()
                    .ok_or(Error::NotFound("Workspace not found"))?,
            )?
        };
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

    fn require(&self, bit: u16) -> Result<(), Error> {
        if self.permissions.contains_bit(bit) {
            Ok(())
        } else {
            Err(access::Error::Forbidden("Missing workspace permission").into())
        }
    }
}

impl WorkspaceService {
    pub fn new(inventory: InventoryService) -> Self {
        Self { inventory }
    }

    pub async fn list(&self, user: i64) -> Result<Vec<Workspace>, Error> {
        workspaces::visible(self.inventory.pool(), user, None)
            .await?
            .into_iter()
            .map(|w| Workspace::new(w, user))
            .collect()
    }

    pub async fn lookup(&self, query: &str) -> Result<Vec<workspaces::Destination>, Error> {
        let q = query.trim().trim_start_matches('@');
        if !(2..=100).contains(&q.chars().count()) {
            return Err(Error::Validation(
                "Search by workspace name, ID or owner username",
            ));
        }
        Ok(workspaces::lookup(self.inventory.pool(), q).await?)
    }

    async fn workspace(tx: &mut Transaction<'_>, user: i64, id: i64) -> Result<Workspace, Error> {
        let row = workspaces::visible(&mut **tx, user, Some(id))
            .await?
            .into_iter()
            .next()
            .ok_or(Error::NotFound("Workspace not found"))?;
        Workspace::new(row, user)
    }

    pub async fn details(&self, user: i64, id: i64) -> Result<Details, Error> {
        let mut tx = self.inventory.pool().begin().await?;
        let workspace = Self::workspace(&mut tx, user, id).await?;
        let mut details = Details {
            grantable: workspace.delegation_limit(&mut tx, id, user).await?,
            workspace,
            members: Vec::new(),
            overrides: Vec::new(),
        };
        let permissions = &details.workspace.permissions;
        if permissions.contains_bit(grants::MEMBERS) {
            details.members = members::list(&mut *tx, id).await?;
            if !permissions.contains_bit(grants::INVITE) {
                details.members.retain(|m| m.accepted_at.is_some());
            }
        }
        if permissions.contains_bit(grants::OVERRIDES) {
            // Only expose exceptions for instances visible to the editor.
            details.overrides = members::visible_overrides(&mut tx, id, user).await?;
        }
        tx.commit().await?;
        Ok(details)
    }

    pub async fn create(&self, principal: &Principal, input: &str) -> Result<Workspace, Error> {
        let name = name(input)?;
        let (mut tx, actor) = self.inventory.authorized(principal).await?;
        actor.require(Permission::WorkspacesCreate)?;
        let id = self.inventory.next_id()?;
        workspaces::create(&mut tx, id, principal.user_id, name).await?;
        let workspace = Self::workspace(&mut tx, principal.user_id, id).await?;
        self.finish(tx, principal, id, "workspace.created", json!({}))
            .await?;
        Ok(workspace)
    }

    pub async fn rename(&self, principal: &Principal, id: i64, input: &str) -> Result<(), Error> {
        let name = name(input)?;
        let (mut tx, _) = self.inventory.authorized(principal).await?;
        Self::workspace(&mut tx, principal.user_id, id)
            .await?
            .require(grants::RENAME)?;
        workspaces::rename(&mut tx, id, name).await?;
        self.finish(tx, principal, id, "workspace.renamed", json!({}))
            .await
    }

    pub async fn delete(&self, principal: &Principal, id: i64) -> Result<(), Error> {
        let (mut tx, _) = self.inventory.authorized(principal).await?;
        if !Self::workspace(&mut tx, principal.user_id, id)
            .await?
            .is_owner
        {
            return Err(access::Error::Forbidden("Only the owner can delete a workspace").into());
        }
        if !workspaces::delete(&mut tx, id).await? {
            return Err(Error::Conflict(
                "Move all instances out of this workspace before deleting it",
            ));
        }
        self.finish(tx, principal, id, "workspace.deleted", json!({}))
            .await
    }

    async fn finish(
        &self,
        mut tx: Transaction<'_>,
        principal: &Principal,
        id: i64,
        action: &'static str,
        details: Value,
    ) -> Result<(), Error> {
        let change = Change {
            actor_id: principal.user_id,
            resource: "workspace",
            resource_id: id,
            action,
            details,
        };
        self.inventory.record(&mut tx, change).await?;
        tx.commit().await?;
        Ok(())
    }
}

mod assignment;
pub(crate) mod blueprint;
mod create;
pub mod favorite;
pub mod gateway;
pub mod menus;
mod name;
mod ports;
pub mod preferences;
pub mod sockets;

use super::{VNodeService, transport::Connection};
use crate::{
    db::{
        instances::{self, Instance, Viewer},
        vnodes::credentials,
    },
    permissions::{Bitfield, Permission, workspaces},
    services::{
        access::Actor,
        context::{Change, Error},
    },
};
use serde::Serialize;
use serde_json::json;

pub use crate::db::instances::Filter;
pub use assignment::Assignment;
pub use create::{Create, Import, Registration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Admin,
    Workspace,
}

impl Scope {
    pub fn viewer(self, actor: &Actor) -> Result<Viewer, Error> {
        if self == Self::Workspace {
            if !actor
                .access
                .effective_instances
                .contains(Permission::InstancesView)
            {
                return Err(crate::services::access::Error::Forbidden(
                    "Missing instance visibility",
                )
                .into());
            }
            return Ok(Viewer::Workspace(actor.principal.user_id));
        }
        actor.require(Permission::AdminAccess)?;
        actor.require(Permission::InstancesView)?;
        Ok(Viewer::Admin(actor.principal.user_id))
    }
}

fn guest_grants(row: &Instance, actor: &Actor) -> Result<Bitfield, Error> {
    let user = actor.principal.user_id;
    let ceiling = &actor.access.effective_instances;
    if row.owner_id == Some(user) || row.workspace_owner == Some(user) {
        return Ok(ceiling.clone());
    }

    let read = |field: &Option<String>| -> Result<Bitfield, Error> {
        field
            .as_ref()
            .ok_or(Error::NotFound("Instance not found"))?
            .parse()
            .map_err(|e| crate::services::access::Error::StoredPermissions(e).into())
    };
    let mut grants = workspaces::effective(
        &read(&row.permissions)?,
        &read(&row.allowed)?,
        &read(&row.denied)?,
    );
    // An override can add a workspace grant, never exceed the member's role.
    grants.intersect(ceiling);
    Ok(grants)
}

fn require_port_access(actor: &Actor) -> Result<(), Error> {
    actor.require(Permission::VNodesView)?;
    actor.require(Permission::VNodesNetworking)?;
    actor.require(Permission::InstancesNetworking)?;
    actor.require(Permission::InstancesPorts)?;
    Ok(())
}

fn authorize(
    actor: &Actor,
    scope: Scope,
    row: &Instance,
    permission: Permission,
) -> Result<(), Error> {
    match scope {
        Scope::Admin if matches!(permission, Permission::InstancesPorts) => {
            require_port_access(actor)?
        }
        Scope::Admin => actor.require(permission)?,
        Scope::Workspace => {
            check_maintenance(scope, row)?;
            if !guest_grants(row, actor)?.contains(permission) {
                return Err(crate::services::access::Error::Forbidden(
                    "Missing instance permission",
                )
                .into());
            }
        }
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Summary {
    id: String,
    name: String,
    kind: Option<String>,
    is_favorite: bool,
    maintenance: bool,
    workspace_id: Option<String>,
    workspace_name: Option<String>,
    permissions: Option<Bitfield>,
    can_move: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    admin: Option<AdminInfo>,
}

#[derive(Serialize)]
struct AdminInfo {
    vnode_id: String,
    label: String,
    remote_id: String,
    owner_id: Option<String>,
    username: Option<String>,
    owner_name: Option<String>,
    can_view_workspace: bool,
}

impl Summary {
    pub fn new(row: Instance, scope: Scope, actor: &Actor) -> Result<Self, Error> {
        let user = actor.principal.user_id;
        Ok(Self {
            permissions: if scope == Scope::Workspace {
                Some(guest_grants(&row, actor)?)
            } else {
                None
            },
            can_move: scope == Scope::Workspace
                && (row.workspace_owner == Some(user) || row.owner_id == Some(user)),
            workspace_id: row.workspace_id.map(|x| x.to_string()),
            workspace_name: row.workspace_name,
            id: row.id.to_string(),
            name: row.name,
            kind: row.kind,
            is_favorite: row.is_favorite,
            maintenance: row.maintenance_mode,
            admin: (scope == Scope::Admin).then(|| AdminInfo {
                vnode_id: row.vnode_id.to_string(),
                label: row.label,
                remote_id: row.remote_id,
                owner_id: row.owner_id.map(|x| x.to_string()),
                username: row.username,
                owner_name: row.owner_name,
                can_view_workspace: actor
                    .access
                    .effective_instances
                    .contains(Permission::InstancesView)
                    && (row.owner_id == Some(user)
                        || row.workspace_owner == Some(user)
                        || row.permissions.is_some()),
            }),
        })
    }
}

#[derive(Serialize)]
pub struct Page {
    instances: Vec<Summary>,
    next_cursor: Option<String>,
}

impl VNodeService {
    pub async fn list_instances(
        &self,
        actor: &Actor,
        scope: Scope,
        filter: Filter,
    ) -> Result<Page, Error> {
        if scope == Scope::Workspace
            && !actor
                .access
                .effective_instances
                .contains(Permission::InstancesView)
        {
            return Ok(Page {
                instances: Vec::new(),
                next_cursor: None,
            });
        }

        let viewer = scope.viewer(actor)?;
        let mut rows = instances::list(self.context.pool(), viewer, filter).await?;
        let more = rows.len() > 100;
        rows.truncate(100);
        Ok(Page {
            next_cursor: rows.last().filter(|_| more).map(|row| row.id.to_string()),
            instances: rows
                .into_iter()
                .map(|row| Summary::new(row, scope, actor))
                .collect::<Result<_, _>>()?,
        })
    }

    pub async fn instance(&self, actor: &Actor, scope: Scope, id: i64) -> Result<Instance, Error> {
        let viewer = scope.viewer(actor)?;
        instances::get(self.context.pool(), id, viewer)
            .await?
            .ok_or(Error::NotFound("Instance not found"))
    }

    pub async fn check_reinstall(&self, actor: &Actor, scope: Scope, id: i64) -> Result<(), Error> {
        let row = self.instance(actor, scope, id).await?;
        authorize(actor, scope, &row, Permission::InstancesReinstall)
    }

    // Recheck the session, roles and assignment together before dispatch. Do not
    // hold the role lock during Incus operations, file transfers or a shell.
    async fn dispatch(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        permission: Permission,
        action: &'static str,
        import: Option<&menus::MenuImport>,
    ) -> Result<(Instance, Connection), Error> {
        let (mut tx, current) = self.context.authorized(&actor.principal).await?;
        let viewer = scope.viewer(&current)?;
        let row = instances::get(&mut *tx, id, viewer)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;
        authorize(&current, scope, &row, permission)?;
        if let Some(import) = import {
            import.check(&mut tx, &current, scope, &row).await?;
        }
        let credentials = credentials::lock(&mut tx, row.vnode_id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;
        let event = Change {
            actor_id: actor.principal.user_id,
            resource: "instance",
            resource_id: id,
            action,
            details: json!({
                "permission": permission as u16,
                "workspace": scope == Scope::Workspace,
                "vnode_id": row.vnode_id.to_string(),
            }),
        };
        self.context.record(&mut tx, event).await?;
        tx.commit().await?;
        Ok((row, self.connect(&credentials).await?))
    }
}

fn check_maintenance(scope: Scope, row: &Instance) -> Result<(), Error> {
    if scope == Scope::Workspace && row.maintenance_mode {
        return Err(Error::Conflict("This instance is under maintenance"));
    }
    Ok(())
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

mod assignment;
pub mod gateway;
pub mod menus;
mod name;
pub mod preferences;
mod registration;
pub mod sockets;
mod suspension;

use super::{
    context::ServiceContext,
    vnodes::{VNodeService, transport::Connection},
};
use crate::{
    db::{
        instances::{self, Instance, Viewer},
        vnodes::credentials,
    },
    permissions::{Bitfield, Permission, workspaces},
    services::{
        access::{AccessError::Forbidden, Actor},
        context::{AuditEvent, ServiceError},
    },
    webhooks::WebhookPublisher,
};
use serde::Serialize;
use serde_json::json;

pub use crate::db::instances::InstanceListFilter;
pub use assignment::Assignment;
pub use registration::{
    CreateInstanceInput, ImportInstanceInput, InstanceRegistration, placement::PlacementProposal,
};

const INSTANCE_PAGE_SIZE: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InstanceScope {
    Admin,
    Workspace,
}

#[derive(Serialize)]
pub struct InstanceSummary {
    id: String,
    name: String,
    kind: Option<String>,
    is_favorite: bool,
    maintenance: bool,
    suspended: bool,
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

#[derive(Serialize)]
pub struct InstancePage {
    instances: Vec<InstanceSummary>,
    next_cursor: Option<String>,
}

#[derive(Clone)]
pub struct InstanceService {
    context: ServiceContext,
    vnodes: VNodeService,
    webhooks: WebhookPublisher,
}

impl InstanceScope {
    pub fn viewer(self, actor: &Actor) -> Result<Viewer, ServiceError> {
        if self == Self::Workspace {
            if !actor
                .access
                .effective_instances
                .contains(Permission::InstancesView)
            {
                return Err(Forbidden("Missing instance visibility").into());
            }
            return Ok(Viewer::Workspace(actor.principal.session()?.user_id));
        }
        actor.require(Permission::AdminAccess)?;
        actor.require(Permission::InstancesView)?;
        Ok(Viewer::Admin(actor.principal.user_id()))
    }

    pub(crate) fn require_instance_permission(
        self,
        actor: &Actor,
        row: &Instance,
        permission: Permission,
    ) -> Result<(), ServiceError> {
        match self {
            InstanceScope::Admin
                if matches!(
                    permission,
                    Permission::InstancesBackupsCreate
                        | Permission::InstancesBackupsDownload
                        | Permission::InstancesBackupsRestore
                        | Permission::InstancesBackupsDelete
                        | Permission::InstancesBackupSlots
                ) =>
            {
                use Permission::*;
                actor.require(InstancesBackupsView)?;
                if matches!(
                    permission,
                    InstancesBackupsCreate | InstancesBackupsDownload | InstancesBackupsRestore
                ) {
                    actor.require(InstancesFilesRead)?;
                }
                if matches!(permission, InstancesBackupsRestore) {
                    actor.require(InstancesFilesWrite)?;
                }
                actor.require(permission)?;
            }
            InstanceScope::Admin
                if row.suspended && matches!(permission, Permission::InstancesStart) =>
            {
                return Err(ServiceError::Conflict(
                    "Unsuspend the instance before starting it",
                ));
            }
            InstanceScope::Admin if matches!(permission, Permission::InstancesPorts) => {
                Self::require_port_access(actor)?
            }
            InstanceScope::Admin => actor.require(permission)?,
            InstanceScope::Workspace => {
                self.check_suspension(row)?;
                self.check_maintenance(row)?;
                if !Self::workspace_permissions(row, actor)?.contains(permission) {
                    return Err(Forbidden("Missing instance permission").into());
                }
            }
        }
        Ok(())
    }

    fn workspace_permissions(row: &Instance, actor: &Actor) -> Result<Bitfield, ServiceError> {
        let user = actor.principal.session()?.user_id;
        let ceiling = &actor.access.effective_instances;
        if row.owner_id == Some(user) || row.workspace_owner == Some(user) {
            return Ok(ceiling.clone());
        }

        let read = |field: &Option<String>| -> Result<Bitfield, ServiceError> {
            field
                .as_ref()
                .ok_or(ServiceError::NotFound("Instance not found"))?
                .parse()
                .map_err(|e| crate::services::access::AccessError::StoredPermissions(e).into())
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

    fn require_port_access(actor: &Actor) -> Result<(), ServiceError> {
        actor.require(Permission::VNodesView)?;
        actor.require(Permission::VNodesNetworking)?;
        actor.require(Permission::InstancesNetworking)?;
        actor.require(Permission::InstancesPorts)?;
        Ok(())
    }

    fn check_maintenance(self, row: &Instance) -> Result<(), ServiceError> {
        if self == InstanceScope::Workspace && row.maintenance_mode {
            return Err(ServiceError::Conflict("This instance is under maintenance"));
        }
        Ok(())
    }

    fn check_suspension(self, row: &Instance) -> Result<(), ServiceError> {
        if self == Self::Workspace && row.suspended {
            return Err(ServiceError::InstanceSuspended);
        }
        Ok(())
    }
}

impl InstanceSummary {
    pub fn new(row: Instance, scope: InstanceScope, actor: &Actor) -> Result<Self, ServiceError> {
        let user_id = actor.principal.user_id();
        let is_owner =
            user_id.is_some() && (row.owner_id == user_id || row.workspace_owner == user_id);

        let permissions = match scope {
            InstanceScope::Workspace => Some(InstanceScope::workspace_permissions(&row, actor)?),
            InstanceScope::Admin => None,
        };

        let admin = if scope == InstanceScope::Admin {
            let can_view_workspace = user_id.is_some()
                && actor
                    .access
                    .effective_instances
                    .contains(Permission::InstancesView)
                && (is_owner || row.permissions.is_some());

            Some(AdminInfo {
                vnode_id: row.vnode_id.to_string(),
                label: row.label,
                remote_id: row.remote_id,
                owner_id: row.owner_id.map(|id| id.to_string()),
                username: row.username,
                owner_name: row.owner_name,
                can_view_workspace,
            })
        } else {
            None
        };

        Ok(Self {
            id: row.id.to_string(),
            name: row.name,
            kind: row.kind,
            is_favorite: row.is_favorite,
            maintenance: row.maintenance_mode,
            suspended: row.suspended,
            workspace_id: row.workspace_id.map(|id| id.to_string()),
            workspace_name: row.workspace_name,
            permissions,
            can_move: scope == InstanceScope::Workspace && is_owner && !row.suspended,
            admin,
        })
    }
}

impl InstanceService {
    pub fn new(context: ServiceContext, vnodes: VNodeService, webhooks: WebhookPublisher) -> Self {
        Self {
            context,
            vnodes,
            webhooks,
        }
    }

    pub async fn list_instances(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        filter: InstanceListFilter,
    ) -> Result<InstancePage, ServiceError> {
        if scope == InstanceScope::Workspace
            && !actor
                .access
                .effective_instances
                .contains(Permission::InstancesView)
        {
            return Ok(InstancePage {
                instances: Vec::new(),
                next_cursor: None,
            });
        }

        let viewer = scope.viewer(actor)?;
        // Fetch one extra instance to tell whether another page exists.
        let limit = (INSTANCE_PAGE_SIZE + 1) as i64;
        let mut rows =
            instances::list_instances(self.context.pool(), viewer, filter, limit).await?;
        let next_cursor = if rows.len() > INSTANCE_PAGE_SIZE {
            rows.truncate(INSTANCE_PAGE_SIZE);
            rows.last().map(|row| row.id.to_string())
        } else {
            None
        };

        let mut instances = Vec::with_capacity(rows.len());
        for row in rows {
            instances.push(InstanceSummary::new(row, scope, actor)?);
        }

        Ok(InstancePage {
            instances,
            next_cursor,
        })
    }

    pub async fn get_instance(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
    ) -> Result<Instance, ServiceError> {
        let viewer = scope.viewer(actor)?;
        let instance = instances::get_instance(self.context.pool(), id, viewer)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        scope.check_suspension(&instance)?;
        Ok(instance)
    }

    pub async fn check_reinstall(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
    ) -> Result<(), ServiceError> {
        let row = self.get_instance(actor, scope, id).await?;
        scope.require_instance_permission(actor, &row, Permission::InstancesReinstall)
    }

    // Recheck the session, roles and assignment together before dispatch. Do not
    // hold the role lock during Incus operations, file transfers or a shell.
    async fn prepare_instance_request(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        permission: Permission,
        action: Option<&'static str>,
        import: Option<&menus::MenuImport>,
    ) -> Result<(Instance, Connection), ServiceError> {
        let (mut tx, current) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let viewer = scope.viewer(&current)?;
        let row = instances::get_instance(&mut *tx, id, viewer)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        scope.require_instance_permission(&current, &row, permission)?;
        if let Some(import) = import {
            import.check(&mut tx, &current, scope, &row).await?;
        }
        let credentials = credentials::lock_vnode_credentials(&mut tx, row.vnode_id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))?;
        if let Some(action) = action {
            let event = AuditEvent {
                actor: actor.principal,
                resource: "instance",
                resource_id: id,
                action,
                details: json!({
                    "permission": permission as u16,
                    "workspace": scope == InstanceScope::Workspace,
                    "vnode_id": row.vnode_id.to_string(),
                }),
            };
            self.context.record_audit_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok((row, self.vnodes.connect(&credentials).await?))
    }
}

pub fn is_valid_remote_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

mod aliases;
mod allocations;
mod input;

use super::{
    VNodeService,
    metrics::{AddressPool, Bridge, PortPool},
    transport::Connection,
};
use crate::{
    db::vnodes::credentials,
    permissions::Permission,
    services::{
        context::{AuditEvent, ServiceError},
        sessions::Principal,
    },
};
use serde::Serialize;
use serde_json::json;

pub use aliases::AliasInput;
pub use allocations::{AllocationPage, GuestNetwork};
pub use input::{AddressPoolInput, BridgeInput, PortPoolInput};

#[derive(Clone, Copy)]
pub enum NetworkResource {
    Network,
    IpPool,
    PortPool,
}

pub enum NetworkSettings {
    Bridge(BridgeInput),
    Addresses(AddressPoolInput),
    Ports(PortPoolInput),
}

pub enum NetworkOperation {
    Create(NetworkSettings),
    Update(String, NetworkSettings),
    Delete(NetworkResource, String),
    Reconcile,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Outcome {
    Bridge(Bridge),
    Addresses(AddressPool),
    Ports(PortPool),
    Removed { deleted: bool },
    Reconciled { pass_completed: bool },
}

impl NetworkResource {
    fn collection(self) -> &'static str {
        match self {
            Self::Network => "/networks",
            Self::IpPool => "/ip-pools",
            Self::PortPool => "/port-pools",
        }
    }

    fn path(self, name: &str) -> Result<String, ServiceError> {
        // Incus may expose external interfaces containing dots. No slashes,
        // URL escapes, query strings or relative path segments are allowed.
        if name.is_empty()
            || name.len() > 48
            || matches!(name, "." | "..")
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b':'))
        {
            return Err(ServiceError::Validation("Invalid network resource name"));
        }
        Ok(format!("{}/{name}", self.collection()))
    }

    fn permissions(self) -> (Permission, Permission, Permission) {
        use Permission::*;
        match self {
            Self::Network => (
                VNodesCreateNetwork,
                VNodesUpdateNetwork,
                VNodesDeleteNetwork,
            ),
            Self::IpPool => (VNodesCreateIpPool, VNodesUpdateIpPool, VNodesDeleteIpPool),
            Self::PortPool => (
                VNodesCreatePortPool,
                VNodesUpdatePortPool,
                VNodesDeletePortPool,
            ),
        }
    }
}

impl NetworkSettings {
    fn resource(&self) -> NetworkResource {
        match self {
            Self::Bridge(_) => NetworkResource::Network,
            Self::Addresses(_) => NetworkResource::IpPool,
            Self::Ports(_) => NetworkResource::PortPool,
        }
    }

    fn validate(&mut self, target: Option<&str>) -> Result<String, ServiceError> {
        let name = match self {
            Self::Bridge(input) => &mut input.name,
            Self::Addresses(input) => &mut input.name,
            Self::Ports(input) => &mut input.name,
        };
        if let Some(target) = target {
            if !name.is_empty() && name != target {
                return Err(ServiceError::Validation(
                    "Network resources cannot be renamed",
                ));
            }
            *name = target.to_owned();
        }
        let name = name.clone();
        match self {
            Self::Bridge(input) => {
                input.validate()?;
                // Only pool updates include the name in the vNode request body.
                if target.is_some() {
                    input.name.clear();
                }
            }
            Self::Addresses(input) => input.validate()?,
            Self::Ports(input) => input.validate()?,
        }
        Ok(name)
    }
}

impl NetworkOperation {
    fn validate(&mut self) -> Result<(Permission, Option<String>), ServiceError> {
        match self {
            Self::Create(settings) => Ok((
                settings.resource().permissions().0,
                Some(settings.validate(None)?),
            )),
            Self::Update(name, settings) => Ok((
                settings.resource().permissions().1,
                Some(settings.validate(Some(name))?),
            )),
            Self::Delete(resource, name) => {
                input::name(
                    name,
                    if matches!(resource, NetworkResource::Network) {
                        15
                    } else {
                        48
                    },
                )?;
                Ok((resource.permissions().2, Some(name.clone())))
            }
            Self::Reconcile => Ok((Permission::VNodesReconcileNetworking, None)),
        }
    }

    async fn send(&self, node: &Connection) -> Result<Outcome, ServiceError> {
        match self {
            Self::Create(settings) | Self::Update(_, settings) => {
                let resource = settings.resource();
                let (path, replace) = match self {
                    Self::Update(name, _) => (resource.path(name)?, true),
                    _ => (resource.collection().to_owned(), false),
                };
                match settings {
                    NetworkSettings::Bridge(input) => {
                        node.save(&path, input, replace).await.map(Outcome::Bridge)
                    }
                    NetworkSettings::Addresses(input) => node
                        .save(&path, input, replace)
                        .await
                        .map(Outcome::Addresses),
                    NetworkSettings::Ports(input) => {
                        node.save(&path, input, replace).await.map(Outcome::Ports)
                    }
                }
            }
            Self::Delete(resource, name) => {
                node.delete_network_resource(&resource.path(name)?).await?;
                Ok(Outcome::Removed { deleted: true })
            }
            Self::Reconcile => {
                node.reconcile().await?;
                Ok(Outcome::Reconciled {
                    pass_completed: true,
                })
            }
        }
    }
}

impl VNodeService {
    pub async fn get_network_resource(
        &self,
        id: i64,
        resource: NetworkResource,
        name: &str,
    ) -> Result<Outcome, ServiceError> {
        let path = resource.path(name)?;
        let _permit = self
            .monitor
            .slots
            .try_acquire()
            .map_err(|_| ServiceError::Busy)?;
        let node = self.connect(&self.credentials(id).await?).await?;
        match resource {
            NetworkResource::Network => node.network_read(&path).await.map(Outcome::Bridge),
            NetworkResource::IpPool => node.network_read(&path).await.map(Outcome::Addresses),
            NetworkResource::PortPool => {
                let mut pool = node.network_read(&path).await?;
                self.apply_pool_aliases(id, std::slice::from_mut(&mut pool))
                    .await?;
                Ok(Outcome::Ports(pool))
            }
        }
    }

    pub async fn list_ip_pools(&self, id: i64) -> Result<Vec<AddressPool>, ServiceError> {
        let _permit = self
            .monitor
            .slots
            .try_acquire()
            .map_err(|_| ServiceError::Busy)?;
        self.connect(&self.credentials(id).await?)
            .await?
            .network_read("/ip-pools")
            .await
    }

    pub async fn list_port_pools(&self, id: i64) -> Result<Vec<PortPool>, ServiceError> {
        let _permit = self
            .monitor
            .slots
            .try_acquire()
            .map_err(|_| ServiceError::Busy)?;
        let mut pools: Vec<PortPool> = self
            .connect(&self.credentials(id).await?)
            .await?
            .network_read("/port-pools")
            .await?;
        self.apply_pool_aliases(id, &mut pools).await?;
        Ok(pools)
    }

    pub async fn change_networking(
        &self,
        principal: &Principal,
        id: i64,
        mut operation: NetworkOperation,
    ) -> Result<Outcome, ServiceError> {
        let (permission, name) = operation.validate()?;
        let (mut transaction, actor) = self
            .context
            .access
            .begin_admin_transaction(principal, permission)
            .await?;
        actor.require(Permission::VNodesView)?;
        actor.require(Permission::VNodesNetworking)?;
        let credentials = credentials::lock_vnode_credentials(&mut transaction, id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))?;

        // Commit the authorized intent before dispatch. Keep database and role locks
        // out of the round trip, and never store a request body or API key.
        let operation_id = self.context.next_id()?.to_string();
        let details = json!({
            "operation_id": operation_id,
            "permission": permission as u16,
            "operation": format!("{permission:?}"),
            "name": name,
        });
        let event = |action| AuditEvent {
            actor: *principal,
            resource: "vnode",
            resource_id: id,
            action,
            details: details.clone(),
        };
        self.context
            .record_audit_event(&mut transaction, event("vnode.networking_requested"))
            .await?;
        transaction.commit().await?;

        let result = async {
            let node = self.connect(&credentials).await?;
            operation.send(&node).await
        }
        .await;

        let action = match &result {
            Ok(_) => "vnode.networking_completed",
            Err(ServiceError::Remote(_)) => "vnode.networking_unconfirmed",
            Err(_) => "vnode.networking_rejected",
        };
        let audit = async {
            let mut transaction = self.context.pool().begin().await?;
            self.context
                .record_audit_event(&mut transaction, event(action))
                .await?;
            transaction.commit().await?;
            Ok::<_, ServiceError>(())
        }
        .await;
        if let Err(error) = audit {
            tracing::error!(%error, %operation_id, action, "Could not record vNode networking outcome");
        }
        result
    }
}

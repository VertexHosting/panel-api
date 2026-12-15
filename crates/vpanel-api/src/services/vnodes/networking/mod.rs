mod aliases;
mod allocations;
mod input;

pub use aliases::AliasInput;
pub use allocations::{AllocationPage, GuestNetwork};
pub use input::{AddressPoolInput, BridgeInput, PortPoolInput};

use super::{
    VNodeService,
    metrics::{AddressPool, Bridge, PortPool},
    transport::Connection,
};
use crate::{
    db::vnodes::credentials,
    permissions::Permission,
    services::{
        inventory::{Change, Error},
        sessions::Principal,
    },
};
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Copy)]
pub enum Resource {
    Network,
    IpPool,
    PortPool,
}

impl Resource {
    fn collection(self) -> &'static str {
        match self {
            Self::Network => "/networks",
            Self::IpPool => "/ip-pools",
            Self::PortPool => "/port-pools",
        }
    }

    fn path(self, name: &str) -> Result<String, Error> {
        // Incus may expose external interfaces containing dots. No slashes,
        // URL escapes, query strings or relative path segments are allowed.
        if name.is_empty()
            || name.len() > 48
            || matches!(name, "." | "..")
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b':'))
        {
            return Err(Error::Validation("Invalid network resource name"));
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

pub enum Settings {
    Bridge(BridgeInput),
    Addresses(AddressPoolInput),
    Ports(PortPoolInput),
}

impl Settings {
    fn resource(&self) -> Resource {
        match self {
            Self::Bridge(_) => Resource::Network,
            Self::Addresses(_) => Resource::IpPool,
            Self::Ports(_) => Resource::PortPool,
        }
    }

    fn validate(&mut self, target: Option<&str>) -> Result<String, Error> {
        let name = match self {
            Self::Bridge(input) => &mut input.name,
            Self::Addresses(input) => &mut input.name,
            Self::Ports(input) => &mut input.name,
        };
        if let Some(target) = target {
            if !name.is_empty() && name != target {
                return Err(Error::Validation("Network resources cannot be renamed"));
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

pub enum Operation {
    Create(Settings),
    Update(String, Settings),
    Delete(Resource, String),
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

impl Operation {
    fn validate(&mut self) -> Result<(Permission, Option<String>), Error> {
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
                    if matches!(resource, Resource::Network) {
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

    async fn send(&self, node: &Connection) -> Result<Outcome, Error> {
        match self {
            Self::Create(settings) | Self::Update(_, settings) => {
                let resource = settings.resource();
                let (path, replace) = match self {
                    Self::Update(name, _) => (resource.path(name)?, true),
                    _ => (resource.collection().to_owned(), false),
                };
                match settings {
                    Settings::Bridge(input) => {
                        node.save(&path, input, replace).await.map(Outcome::Bridge)
                    }
                    Settings::Addresses(input) => node
                        .save(&path, input, replace)
                        .await
                        .map(Outcome::Addresses),
                    Settings::Ports(input) => {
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
    pub async fn network_resource(
        &self,
        id: i64,
        resource: Resource,
        name: &str,
    ) -> Result<Outcome, Error> {
        let path = resource.path(name)?;
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
        let node = self.connect(&self.credentials(id).await?).await?;
        match resource {
            Resource::Network => node.network_read(&path).await.map(Outcome::Bridge),
            Resource::IpPool => node.network_read(&path).await.map(Outcome::Addresses),
            Resource::PortPool => {
                let mut pool = node.network_read(&path).await?;
                self.apply_pool_aliases(id, std::slice::from_mut(&mut pool))
                    .await?;
                Ok(Outcome::Ports(pool))
            }
        }
    }

    pub async fn address_pools(&self, id: i64) -> Result<Vec<AddressPool>, Error> {
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
        self.connect(&self.credentials(id).await?)
            .await?
            .network_read("/ip-pools")
            .await
    }

    pub async fn port_pools(&self, id: i64) -> Result<Vec<PortPool>, Error> {
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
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
        mut operation: Operation,
    ) -> Result<Outcome, Error> {
        let (permission, name) = operation.validate()?;
        let (mut transaction, actor) = self.inventory.begin(principal, permission).await?;
        actor.require(Permission::VNodesView)?;
        actor.require(Permission::VNodesNetworking)?;
        let credentials = credentials::lock(&mut transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;

        // Commit the authorized intent before dispatch. Keep database and role locks
        // out of the round trip, and never store a request body or API key.
        let operation_id = self.inventory.next_id()?.to_string();
        let details = json!({
            "operation_id": operation_id,
            "permission": permission as u16,
            "operation": format!("{permission:?}"),
            "name": name,
        });
        let event = |action| Change {
            actor_id: principal.user_id,
            resource: "vnode",
            resource_id: id,
            action,
            details: details.clone(),
        };
        self.inventory
            .record(&mut transaction, event("vnode.networking_requested"))
            .await?;
        transaction.commit().await?;

        let result = async {
            let node = self.connect(&credentials).await?;
            operation.send(&node).await
        }
        .await;

        let action = match &result {
            Ok(_) => "vnode.networking_completed",
            Err(Error::Remote(_)) => "vnode.networking_unconfirmed",
            Err(_) => "vnode.networking_rejected",
        };
        let audit = async {
            let mut transaction = self.inventory.pool().begin().await?;
            self.inventory
                .record(&mut transaction, event(action))
                .await?;
            transaction.commit().await?;
            Ok::<_, Error>(())
        }
        .await;
        if let Err(error) = audit {
            tracing::error!(%error, %operation_id, action, "Could not record vNode networking outcome");
        }
        result
    }
}

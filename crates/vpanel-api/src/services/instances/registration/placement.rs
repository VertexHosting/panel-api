use super::{Actor, CreateInstanceInput, InstanceService, ServiceError, name};
use crate::{
    db::{
        Transaction,
        vnodes::{
            VNode,
            placement::{self, Candidate},
        },
    },
    services::vnodes::{
        metrics::{Bridge, Pools, PortPool},
        monitoring::placement_score,
    },
};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

#[derive(Serialize)]
pub struct PlacementProposal {
    vnode_id: String,
    label: String,
    pub(super) score: u8,
    networking: Value,
    #[serde(skip)]
    pub(super) node: Candidate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacementNetwork {
    #[serde(default)]
    automatic: bool,
    #[serde(default)]
    ports: Vec<PlacementPort>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacementPort {
    name: String,
    protocol: String,
    guest_port: u16,
    interface: Option<String>,
    pool: Option<String>,
    address: Option<String>,
    public_port: Option<u16>,
}

impl PlacementProposal {
    pub(super) fn take_networking(&mut self) -> Value {
        let mut network = self.networking.take();
        // The public alias is for confirmation only. vNode takes a pool name.
        if let Some(ports) = network.get_mut("ports").and_then(Value::as_array_mut) {
            for port in ports {
                if let Some(fields) = port.as_object_mut() {
                    fields.remove("address");
                }
            }
        }
        network
    }

    pub(super) async fn reserve(
        &self,
        tx: &mut Transaction<'_>,
        current: &VNode,
        instance: i64,
    ) -> Result<(), ServiceError> {
        if current.id != self.node.id
            || current.location_id != self.node.location_id
            || current.updated_at != self.node.updated_at
            || !placement::claim_placement(tx, current.id, instance, self.node.hold_id).await?
        {
            return Err(ServiceError::Conflict(
                "This vNode changed or was just claimed. Check placement again.",
            ));
        }
        Ok(())
    }
}

impl InstanceService {
    pub async fn preview_instance_placement(
        &self,
        actor: &Actor,
        request: &CreateInstanceInput,
    ) -> Result<PlacementProposal, ServiceError> {
        request.authorize(actor)?;
        request.validate()?;
        name::validate_instance_name(&request.name)?;
        if request.vnode_id.is_some() || request.expected_vnode_id.is_some() {
            return Err(ServiceError::Validation(
                "Choose a location to preview automatic placement",
            ));
        }
        self.select_placement(request).await
    }

    pub(super) async fn select_placement(
        &self,
        request: &CreateInstanceInput,
    ) -> Result<PlacementProposal, ServiceError> {
        let location = request
            .location_id
            .as_ref()
            .ok_or(ServiceError::Validation("Choose a location"))?;
        let expected = request.expected_vnode_id.as_ref().map(|id| id.0);
        let network = PlacementNetwork::parse(&request.networking, expected.is_some())?;
        let nodes =
            placement::list_placement_candidates(self.context.pool(), location.0, expected).await?;
        if nodes.is_empty()
            && let Some(location) =
                crate::db::vnode_locations::get_vnode_location(self.context.pool(), location.0)
                    .await?
            && !location.accepts_deployments
        {
            return Err(ServiceError::Conflict(
                "New deployments are paused for this location",
            ));
        }
        tokio::time::timeout(
            Duration::from_secs(20),
            self.find_placement(request, nodes, network),
        )
        .await
        .map_err(|_| ServiceError::Busy)?
    }

    async fn find_placement(
        &self,
        request: &CreateInstanceInput,
        nodes: Vec<Candidate>,
        network: PlacementNetwork,
    ) -> Result<PlacementProposal, ServiceError> {
        // Limit fan-out across a large location. Only inspect network pools
        // after ranking, starting with the lowest adjusted load.
        let mut checks = stream::iter(nodes)
            .map(|node| async move {
                let score = self.score_candidate(&node, request).await;
                (node, score)
            })
            .buffer_unordered(6);
        let mut ranked = Vec::new();
        while let Some((node, score)) = checks.next().await {
            if let Some(score) = skip_unavailable_vnode(score)?.flatten() {
                ranked.push((score, node));
            }
        }
        ranked.sort_by_key(|(score, node)| (*score, node.id));
        for (score, node) in ranked {
            let networking = if network.automatic {
                let capacity = tokio::try_join!(
                    self.vnodes.get_network_capacity(node.id),
                    self.vnodes.list_networks(node.id)
                );
                let Some((pools, bridges)) = skip_unavailable_vnode(capacity)? else {
                    continue;
                };
                let Some(plan) = network.plan(&pools, &bridges) else {
                    continue;
                };
                plan
            } else {
                json!({})
            };
            return Ok(PlacementProposal {
                vnode_id: node.id.to_string(),
                label: node.label.clone(),
                node,
                score,
                networking,
            });
        }
        Err(ServiceError::Conflict(
            if request.expected_vnode_id.is_some() {
                "This placement is no longer available. Review the vNode and ports again."
            } else {
                "No available vNode in this location fits the requested resources, architecture and networking."
            },
        ))
    }

    async fn score_candidate(
        &self,
        node: &Candidate,
        request: &CreateInstanceInput,
    ) -> Result<Option<u8>, ServiceError> {
        let Some(sample) = self
            .vnodes
            .placement_sample(node.id, node.remote_id.as_deref())
            .await?
        else {
            return Ok(None);
        };
        let host = sample.host;
        if let Some(architecture) = &request.architecture
            && *architecture != host.cpu.architecture
        {
            return Ok(None);
        }
        let Some(free) = host.provisioning else {
            return Ok(None);
        };
        if !free.fits(
            request.cpu.get(),
            request.memory_mib.get(),
            request.disk_mib.get(),
        ) {
            return Ok(None);
        }
        Ok(placement_score(
            host.load.map(|load| load.score),
            node.load_offset,
            false,
        ))
    }
}

impl PlacementNetwork {
    fn parse(value: &Value, confirming: bool) -> Result<Self, ServiceError> {
        let mut net: Self = serde_json::from_value(value.clone()).map_err(|_| ServiceError::Validation(
            "Use automatic networking and single ports, or choose a specific vNode for custom interfaces",
        ))?;
        if net.ports.len() > 64 || (!net.automatic && !net.ports.is_empty()) {
            return Err(ServiceError::Validation(
                "Enable automatic networking and choose up to 64 ports",
            ));
        }
        let mut names = HashSet::new();
        for port in &net.ports {
            if port.name.len() > 48
                || !port.name.starts_with(|c: char| c.is_ascii_alphanumeric())
                || !port
                    .name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                || !names.insert(port.name.to_ascii_uppercase().replace('-', "_"))
                || !matches!(port.protocol.as_str(), "tcp" | "udp")
                || port.interface.as_deref().is_some_and(|name| name != "eth0")
                || port.guest_port == 0
                || port.public_port == Some(0)
            {
                return Err(ServiceError::Validation(
                    "Use unique port identifiers, TCP or UDP and valid ports on eth0",
                ));
            }
            if confirming && (port.pool.is_none() || port.public_port.is_none()) {
                return Err(ServiceError::Validation(
                    "Confirm each port using the proposed pool and public port",
                ));
            }
        }
        // Satisfy pinned ports before choosing from the remaining free ranges.
        net.ports
            .sort_by_key(|port| (port.public_port.is_none(), port.pool.is_none()));
        Ok(net)
    }

    fn plan(&self, pools: &Pools, bridges: &[Bridge]) -> Option<Value> {
        // A node must have exactly one usable default bridge with spare addresses.
        let mut selected = None;
        for pool in &pools.ip_pools {
            let Some((name, free)) = pool.automatic_bridge() else {
                continue;
            };
            if !bridges.iter().any(|bridge| bridge.can_attach(name)) {
                continue;
            }
            if !free || selected.is_some() {
                return None;
            }
            selected = Some(name);
        }
        let bridge = selected?;

        let mut used = HashSet::new();
        let mut ports = Vec::new();
        for port in &self.ports {
            let (pool, number) = port.select_port(bridge, &pools.port_pools, &mut used)?;
            ports.push(json!({
                "address": pool.public_address.as_ref().unwrap_or(&pool.listen_address),
                "name": port.name,
                "protocol": port.protocol,
                "guest_port": port.guest_port,
                "pool": pool.name,
                "public_port": number
            }));
        }
        let mut networking = json!({"automatic": true});
        if !ports.is_empty() {
            networking["ports"] = Value::Array(ports);
        }
        Some(networking)
    }
}

impl PlacementPort {
    fn matches_pool(&self, bridge: &str, pool: &PortPool) -> bool {
        if pool.network != bridge
            || pool.protocol != self.protocol
            || pool.listen_address.contains(':')
        {
            return false;
        }
        if let Some(address) = &self.address {
            let public = pool.public_address.as_ref().unwrap_or(&pool.listen_address);
            if address != public {
                return false;
            }
        }
        self.pool.as_ref().is_none_or(|name| *name == pool.name)
    }

    fn select_port<'a>(
        &self,
        bridge: &str,
        pools: &'a [PortPool],
        used: &mut HashSet<(&'a str, &'a str, u16)>,
    ) -> Option<(&'a PortPool, u16)> {
        // Try the preferred number on every pool before choosing a fallback.
        let preferred = self.public_port.unwrap_or(self.guest_port);
        for pool in pools {
            if self.matches_pool(bridge, pool)
                && pool.available(preferred, preferred)
                && used.insert((&pool.listen_address, &pool.protocol, preferred))
            {
                return Some((pool, preferred));
            }
        }
        if self.public_port.is_some() {
            return None;
        }

        for pool in pools {
            if !self.matches_pool(bridge, pool) {
                continue;
            }
            for number in pool.free_ports() {
                if number > 0 && used.insert((&pool.listen_address, &pool.protocol, number)) {
                    return Some((pool, number));
                }
            }
        }
        None
    }
}

// One unreachable node must not prevent placement on another. Local failures
// (including a saturated monitor) should not be reported as missing capacity.
fn skip_unavailable_vnode<T>(result: Result<T, ServiceError>) -> Result<Option<T>, ServiceError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(
            ServiceError::Remote(_)
            | ServiceError::Dns(_)
            | ServiceError::DnsTimeout(_)
            | ServiceError::NotFound(_)
            | ServiceError::StoredCredentials { .. }
            | ServiceError::InvalidStoredToken(_),
        ) => Ok(None),
        Err(error) => Err(error),
    }
}

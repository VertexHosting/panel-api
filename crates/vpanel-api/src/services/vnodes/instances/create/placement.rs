use super::{Actor, Create, Error, VNodeService, name};
use crate::{
    db::{
        Transaction,
        vnodes::{
            VNode,
            placement::{self, Candidate},
        },
    },
    services::vnodes::{
        metrics::{Bridge, Pools},
        monitoring::placement_score,
    },
};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

#[derive(Serialize)]
pub struct Proposal {
    vnode_id: String,
    label: String,
    pub(super) score: u8,
    networking: Value,
    #[serde(skip)]
    pub(super) node: Candidate,
}

impl Proposal {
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
    ) -> Result<(), Error> {
        if current.id != self.node.id
            || current.location_id != self.node.location_id
            || current.updated_at != self.node.updated_at
            || !placement::claim(tx, current.id, instance, self.node.hold_id).await?
        {
            return Err(Error::Conflict(
                "This vNode changed or was just claimed. Check placement again.",
            ));
        }
        Ok(())
    }
}

impl VNodeService {
    pub async fn preview_placement(
        &self,
        actor: &Actor,
        request: &Create,
    ) -> Result<Proposal, Error> {
        request.authorize(actor)?;
        request.validate()?;
        name::validate(&request.name)?;
        if request.vnode_id.is_some() || request.expected_vnode_id.is_some() {
            return Err(Error::Validation(
                "Choose a location to preview automatic placement",
            ));
        }
        self.select_placement(request).await
    }

    pub(super) async fn select_placement(&self, request: &Create) -> Result<Proposal, Error> {
        let location = request
            .location_id
            .as_ref()
            .ok_or(Error::Validation("Choose a location"))?;
        let expected = request.expected_vnode_id.as_ref().map(|id| id.0);
        let network = Network::parse(&request.networking, expected.is_some())?;
        let nodes = placement::candidates(self.context.pool(), location.0, expected).await?;
        if nodes.is_empty()
            && let Some(location) =
                crate::db::vnode_locations::get(self.context.pool(), location.0).await?
            && !location.accepts_deployments
        {
            return Err(Error::Conflict(
                "New deployments are paused for this location",
            ));
        }
        tokio::time::timeout(
            Duration::from_secs(20),
            self.find_placement(request, nodes, network),
        )
        .await
        .map_err(|_| Error::Busy)?
    }

    async fn find_placement(
        &self,
        request: &Create,
        nodes: Vec<Candidate>,
        network: Network,
    ) -> Result<Proposal, Error> {
        // Limit fan-out across a large location. Only inspect network pools
        // after ranking, starting with the lowest adjusted load.
        let mut checks = stream::iter(nodes)
            .map(|node| async move {
                let score = self.rank(&node, request).await;
                (node, score)
            })
            .buffer_unordered(6);
        let mut ranked = Vec::new();
        while let Some((node, score)) = checks.next().await {
            if let Some(score) = usable(score)?.flatten() {
                ranked.push((score, node));
            }
        }
        ranked.sort_by_key(|(score, node)| (*score, node.id));
        for (score, node) in ranked {
            let networking = if network.automatic {
                let capacity = tokio::try_join!(self.pools(node.id), self.bridges(node.id));
                let Some((pools, bridges)) = usable(capacity)? else {
                    continue;
                };
                let Some(plan) = network.plan(&pools, &bridges) else {
                    continue;
                };
                plan
            } else {
                json!({})
            };
            return Ok(Proposal {
                vnode_id: node.id.to_string(),
                label: node.label.clone(),
                node,
                score,
                networking,
            });
        }
        Err(Error::Conflict(if request.expected_vnode_id.is_some() {
            "This placement is no longer available. Review the vNode and ports again."
        } else {
            "No available vNode in this location fits the requested resources, architecture and networking."
        }))
    }

    async fn rank(&self, node: &Candidate, request: &Create) -> Result<Option<u8>, Error> {
        let Some(sample) = self
            .placement_sample(node.id, node.remote_id.as_deref())
            .await?
        else {
            return Ok(None);
        };
        let host = sample.host;
        if request
            .architecture
            .as_ref()
            .is_some_and(|arch| *arch != host.cpu.architecture)
            || !host.provisioning.is_some_and(|free| {
                free.fits(
                    request.cpu.get(),
                    request.memory_mib.get(),
                    request.disk_mib.get(),
                )
            })
        {
            return Ok(None);
        }
        Ok(placement_score(
            host.load.map(|load| load.score),
            node.load_offset,
            false,
        ))
    }
}

// One unreachable node must not prevent placement on another. Local failures
// (including a saturated monitor) should not be reported as missing capacity.
fn usable<T>(result: Result<T, Error>) -> Result<Option<T>, Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(
            Error::Remote(_)
            | Error::Dns(_)
            | Error::DnsTimeout(_)
            | Error::NotFound(_)
            | Error::StoredCredentials { .. }
            | Error::InvalidStoredToken(_),
        ) => Ok(None),
        Err(error) => Err(error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Network {
    #[serde(default)]
    automatic: bool,
    #[serde(default)]
    ports: Vec<Port>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Port {
    name: String,
    protocol: String,
    guest_port: u16,
    interface: Option<String>,
    pool: Option<String>,
    address: Option<String>,
    public_port: Option<u16>,
}

impl Network {
    fn parse(value: &Value, confirming: bool) -> Result<Self, Error> {
        let mut net: Self = serde_json::from_value(value.clone()).map_err(|_| Error::Validation(
            "Use automatic networking and single ports, or choose a specific vNode for custom interfaces",
        ))?;
        if net.ports.len() > 64 || (!net.automatic && !net.ports.is_empty()) {
            return Err(Error::Validation(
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
                return Err(Error::Validation(
                    "Use unique port identifiers, TCP or UDP and valid ports on eth0",
                ));
            }
            if confirming && (port.pool.is_none() || port.public_port.is_none()) {
                return Err(Error::Validation(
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
        let mut defaults = pools
            .ip_pools
            .iter()
            .filter_map(|p| p.automatic_bridge())
            .filter(|(name, _)| bridges.iter().any(|b| b.can_attach(name)));
        let (bridge, free) = defaults.next()?;
        if !free || defaults.next().is_some() {
            return None;
        }

        let mut used = HashSet::new();
        let mut ports = Vec::new();
        for port in &self.ports {
            let matching = pools.port_pools.iter().filter(|pool| {
                pool.network == bridge
                    && pool.protocol == port.protocol
                    && !pool.listen_address.contains(':')
                    && port.address.as_ref().is_none_or(|address| {
                        address == pool.public_address.as_ref().unwrap_or(&pool.listen_address)
                    })
                    && port.pool.as_ref().is_none_or(|name| *name == pool.name)
            });
            let preferred = port.public_port.unwrap_or(port.guest_port);
            let (pool, number) = matching
                .clone()
                .find_map(|pool| {
                    (pool.available(preferred, preferred)
                        && used.insert((&pool.listen_address, &pool.protocol, preferred)))
                    .then_some((pool, preferred))
                })
                .or_else(|| {
                    if port.public_port.is_some() {
                        return None;
                    }
                    matching.into_iter().find_map(|pool| {
                        let number = pool.free_ports().find(|&n| {
                            n > 0 && used.insert((&pool.listen_address, &pool.protocol, n))
                        })?;
                        Some((pool, number))
                    })
                })?;
            ports.push(json!({
                "address": pool.public_address.as_ref().unwrap_or(&pool.listen_address),
                "name":port.name, "protocol":port.protocol, "guest_port":port.guest_port,
                "pool":pool.name, "public_port":number
            }));
        }
        let mut networking = json!({"automatic": true});
        if !ports.is_empty() {
            networking["ports"] = Value::Array(ports);
        }
        Some(networking)
    }
}

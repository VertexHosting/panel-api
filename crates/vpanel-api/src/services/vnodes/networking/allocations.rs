use crate::{
    db::{
        instances::{
            self,
            preferences::{self, Names},
        },
        vnodes::aliases::Aliases,
    },
    services::{
        context::ServiceError,
        instances::is_valid_remote_id,
        vnodes::{VNodeService, transport::Connection},
    },
};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, time::Duration};
use tokio::time::{Instant, timeout_at};

// Keep device configuration and raw creation requests out of both summaries
// and customer responses.
#[derive(Deserialize, Serialize)]
pub struct GuestNetwork {
    interfaces: Vec<Assignment>,
    ports: Vec<Assignment>,
}

#[derive(Deserialize, Serialize)]
struct Assignment {
    name: String,
    #[serde(default, skip_serializing)]
    device_key: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
    network: String,
    state: String,
    addresses: Vec<Address>,
    port: Option<Forward>,
}

#[derive(Deserialize, Serialize)]
struct Address {
    pool: String,
    address: IpAddr,
}

#[derive(Deserialize, Serialize)]
struct Forward {
    pool: Option<String>,
    network_interface: String,
    protocol: String,
    listen_address: IpAddr,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    public_address: Option<String>,
    target_address: IpAddr,
    public: Range,
    guest: Range,
}

#[derive(Deserialize, Serialize)]
struct Range {
    start: u16,
    end: u16,
}

#[derive(Serialize)]
pub struct AllocationPage {
    instances: Vec<Guest>,
    next_cursor: Option<String>,
}

#[derive(Serialize)]
struct Guest {
    id: String,
    name: String,
    networking: Option<GuestNetwork>,
}

impl GuestNetwork {
    pub fn port_device(&self, name: &str) -> Option<&str> {
        self.ports
            .iter()
            .find(|item| item.name == name && item.port.is_some() && !item.device_key.is_empty())
            .map(|item| item.device_key.as_str())
    }

    fn apply_metadata(&mut self, id: i64, aliases: &Aliases, names: &Names) {
        for item in &mut self.ports {
            if let Some(port) = &mut item.port {
                port.public_address = aliases.get(&port.listen_address.to_string()).cloned();
                item.display_name = names
                    .get(&id)
                    .and_then(|labels| labels.get(&item.device_key))
                    .cloned();
            }
        }
    }
}

impl VNodeService {
    pub async fn network_view(
        &self,
        node: i64,
        instance: i64,
        mut data: serde_json::Value,
        customer: bool,
    ) -> Result<serde_json::Value, ServiceError> {
        use crate::services::vnodes::transport::Failure;
        use serde_json::{Value, json};

        if customer {
            let mut network: GuestNetwork =
                serde_json::from_value(data).map_err(|_| Failure::InvalidResponse)?;
            if !network.ports.is_empty() {
                let aliases = self.list_allocation_aliases(node).await?;
                let names =
                    preferences::list_allocation_names(self.context.pool(), &[instance]).await?;
                network.apply_metadata(instance, &aliases, &names);
            }
            data = json!(network);
            if let Some(ports) = data["ports"].as_array_mut() {
                for item in ports {
                    if let Some(alias) = item["port"]["public_address"].as_str() {
                        item["port"]["listen_address"] = json!(alias);
                    }
                }
            }
            return Ok(data);
        }

        // Keep the full diagnostics and real bind address for administrators.
        if let Some(ports) = data["ports"].as_array_mut()
            && !ports.is_empty()
        {
            let aliases = self.list_allocation_aliases(node).await?;
            let names =
                preferences::list_allocation_names(self.context.pool(), &[instance]).await?;
            for item in ports {
                let name = item["device_key"]
                    .as_str()
                    .and_then(|key| names.get(&instance)?.get(key));
                item["display_name"] = json!(name);
                if let Some(port) = item.get_mut("port").and_then(Value::as_object_mut) {
                    let alias = port
                        .get("listen_address")
                        .and_then(Value::as_str)
                        .and_then(|ip| aliases.get(ip));
                    port.insert("public_address".into(), json!(alias));
                }
            }
        }
        Ok(data)
    }

    pub async fn list_allocations(
        &self,
        id: i64,
        before: Option<i64>,
        limit: i64,
    ) -> Result<AllocationPage, ServiceError> {
        let _permit = self
            .monitor
            .slots
            .try_acquire()
            .map_err(|_| ServiceError::Busy)?;
        let node = self.connect(&self.credentials(id).await?).await?;
        let mut rows =
            instances::list_instance_registrations(self.context.pool(), id, before, limit + 1)
                .await?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let next_cursor = rows.last().filter(|_| more).map(|row| row.id.to_string());

        // vNode reports assignments per guest. Bound the total wait and load,
        // preserving partial results when one guest cannot be inspected.
        let aliases = self.list_allocation_aliases(id).await?;
        let ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
        let names = preferences::list_allocation_names(self.context.pool(), &ids).await?;
        let deadline = Instant::now() + Duration::from_secs(12);
        let instances = stream::iter(rows)
            .map(|row| read_guest(&node, row, deadline, &aliases, &names))
            .buffered(4)
            .collect()
            .await;

        Ok(AllocationPage {
            instances,
            next_cursor,
        })
    }
}

async fn read_guest(
    node: &Connection,
    row: instances::Registration,
    deadline: Instant,
    aliases: &Aliases,
    names: &Names,
) -> Guest {
    let mut networking: Option<GuestNetwork> =
        if is_valid_remote_id(&row.remote_id) && Instant::now() < deadline {
            let path = format!("/instances/{}/networking", row.remote_id);
            timeout_at(deadline, node.network_read(&path))
                .await
                .ok()
                .and_then(Result::ok)
        } else {
            None
        };
    if let Some(network) = &mut networking {
        network.apply_metadata(row.id, aliases, names);
    }
    Guest {
        id: row.id.to_string(),
        name: row.name,
        networking,
    }
}

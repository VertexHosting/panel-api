use super::CreateInstanceInput;
use crate::services::{
    context::ServiceError,
    vnodes::{metrics::PortPool, transport::Connection},
};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct PortAllocationRequest<'a> {
    pool: Option<&'a str>,
    protocol: Option<&'a str>,
    interface: Option<&'a str>,
    public_port: Option<u16>,
    count: Option<u16>,
}

impl CreateInstanceInput {
    // vNode validates direct ports before creation, but may defer named pool
    // checks until the guest exists. Recheck the selection before submitting it.
    pub(super) async fn validate_port_allocations(
        &self,
        node: &Connection,
    ) -> Result<(), ServiceError> {
        let network = &self.networking;
        let Some(ports) = network.get("ports") else {
            return Ok(());
        };
        let requests = Vec::<PortAllocationRequest>::deserialize(ports)
            .map_err(|_| ServiceError::Validation("Invalid port allocations"))?;
        if requests.len() > 64 {
            return Err(ServiceError::Validation(
                "Choose at most 64 port allocations",
            ));
        }
        if requests.iter().all(|request| request.pool.is_none()) {
            return Ok(());
        }

        let pools: Vec<PortPool> = node.network_read("/port-pools").await?;
        let interfaces = network["interfaces"].as_array();
        let mut claimed = HashSet::new();
        for request in requests {
            let Some(name) = request.pool else { continue };
            let pool =
                pools
                    .iter()
                    .find(|pool| pool.name == name)
                    .ok_or(ServiceError::Conflict(
                        "The selected port pool no longer exists",
                    ))?;
            if request
                .protocol
                .is_some_and(|protocol| protocol != pool.protocol)
            {
                return Err(ServiceError::Validation(
                    "Protocol does not match the port pool",
                ));
            }

            let nic = request.interface.unwrap_or("eth0");
            let ipv6 = pool.listen_address.contains(':');
            let compatible = match interfaces {
                Some(list) if !list.is_empty() => list.iter().any(|item| {
                    item["name"] == nic
                        && item["network"] == pool.network
                        && item[if ipv6 { "ipv6" } else { "ipv4" }]["pool"].is_string()
                }),
                _ => nic == "eth0" && !ipv6,
            };
            if !compatible {
                return Err(ServiceError::Validation(
                    "The port pool needs an interface on its bridge with a matching IP family",
                ));
            }

            // Keep vNode's native automatic selection for unspecified public ports.
            let Some(first) = request.public_port else {
                continue;
            };
            let count = request.count.unwrap_or(1);
            if !(1..=256).contains(&count) {
                return Err(ServiceError::Validation("Use a range of 1–256 ports"));
            }
            let last = first
                .checked_add(count - 1)
                .ok_or(ServiceError::Validation("Port range exceeds 65535"))?;
            if !pool.available(first, last) {
                return Err(ServiceError::Conflict(
                    "A selected port is no longer available. Refresh allocations and try again.",
                ));
            }
            if (first..=last).any(|port| !claimed.insert((name, port))) {
                return Err(ServiceError::Validation(
                    "Choose a distinct allocation for each port",
                ));
            }
        }
        Ok(())
    }
}

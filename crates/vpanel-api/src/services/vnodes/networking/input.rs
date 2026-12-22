use crate::services::context::ServiceError;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BridgeInput {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    description: String,
    // An explicit null disables that family. New bridges default to dual stack.
    #[serde(default = "automatic")]
    ipv6: Option<Family>,
    #[serde(default = "automatic")]
    ipv4: Option<Family>,
    dns_domain: Option<String>,
    #[serde(default)]
    dns_mode: DnsMode,
    #[serde(default)]
    dns_nameservers: Vec<IpAddr>,
    #[serde(default)]
    blocked_destinations: Vec<String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum DnsMode {
    #[default]
    Managed,
    Dynamic,
    None,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Family {
    address: String,
    #[serde(default = "enabled")]
    nat: bool,
    #[serde(default = "enabled")]
    dhcp: bool,
    #[serde(default)]
    dhcp_ranges: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AddressPoolInput {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub network: String,
    addresses: Vec<String>,
    #[serde(default)]
    reserved: Vec<String>,
    #[serde(default)]
    public: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PortPoolInput {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub network: String,
    listen_address: IpAddr,
    protocol: Protocol,
    ports: Vec<Window>,
    #[serde(default)]
    reserved: Vec<Window>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Protocol {
    Tcp,
    Udp,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Window {
    start: u16,
    end: u16,
}

impl BridgeInput {
    pub(super) fn validate(&self) -> Result<(), ServiceError> {
        name(&self.name, 15)?;
        if self.description.len() > 512 || self.description.chars().any(char::is_control) {
            return Err(ServiceError::Validation(
                "Use a single-line description up to 512 bytes",
            ));
        }
        if self.dns_nameservers.len() > 8 || self.blocked_destinations.len() > 64 {
            return Err(ServiceError::Validation(
                "Use up to 8 DNS servers and 64 blocked destinations",
            ));
        }
        for (ipv6, family) in [(true, &self.ipv6), (false, &self.ipv4)] {
            let Some(family) = family else { continue };
            if family.address != "auto" {
                let valid = family
                    .address
                    .split_once('/')
                    .is_some_and(|(address, prefix)| {
                        address
                            .parse::<IpAddr>()
                            .is_ok_and(|ip| ip.is_ipv6() == ipv6)
                            && prefix
                                .parse::<u8>()
                                .is_ok_and(|n| n <= if ipv6 { 128 } else { 32 })
                    });
                if !valid {
                    return Err(ServiceError::Validation(if ipv6 {
                        "Use an IPv6 gateway and prefix such as fd00:44::1/64"
                    } else {
                        "Use an IPv4 gateway and prefix such as 10.44.0.1/24"
                    }));
                }
            }
            if family.dhcp_ranges.len() > 64
                || (!family.dhcp_ranges.is_empty() && (!family.dhcp || family.address == "auto"))
            {
                return Err(ServiceError::Validation(
                    "Use up to 64 DHCP ranges with DHCP enabled and an explicit subnet",
                ));
            }
        }
        Ok(())
    }
}

impl AddressPoolInput {
    pub(super) fn validate(&self) -> Result<(), ServiceError> {
        name(&self.name, 48)?;
        name(&self.network, 15)?;
        if !(1..=128).contains(&self.addresses.len()) || self.reserved.len() > 128 {
            return Err(ServiceError::Validation(
                "Supply 1–128 address ranges and up to 128 reservations",
            ));
        }
        Ok(())
    }
}

impl PortPoolInput {
    pub(super) fn validate(&mut self) -> Result<(), ServiceError> {
        name(&self.name, 48)?;
        name(&self.network, 15)?;
        for ranges in [&mut self.ports, &mut self.reserved] {
            ranges.sort_by_key(|r| r.start);
            if ranges.len() > 128
                || ranges.iter().any(|r| r.start == 0 || r.end < r.start)
                || ranges.windows(2).any(|w| w[0].end >= w[1].start)
            {
                return Err(ServiceError::Validation(
                    "Use up to 128 non-overlapping ranges between 1 and 65535",
                ));
            }
        }
        let count: u32 = self
            .ports
            .iter()
            .map(|r| u32::from(r.end - r.start) + 1)
            .sum();
        if !(1..=4096).contains(&count) {
            return Err(ServiceError::Validation("A pool must contain 1–4096 ports"));
        }
        if self.reserved.iter().any(|r| {
            !self
                .ports
                .iter()
                .any(|p| p.start <= r.start && p.end >= r.end)
        }) {
            return Err(ServiceError::Validation(
                "Reserved ports must be inside a pool range",
            ));
        }
        Ok(())
    }
}

pub(super) fn name(value: &str, max: usize) -> Result<(), ServiceError> {
    if value.len() > max
        || !value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(ServiceError::Validation(
            "Use letters, digits, hyphens or underscores. Start with a letter or digit. Bridges allow 15 characters and pools allow 48.",
        ));
    }
    Ok(())
}

fn enabled() -> bool {
    true
}

fn automatic() -> Option<Family> {
    Some(Family {
        address: "auto".into(),
        nat: true,
        dhcp: true,
        dhcp_ranges: vec![],
    })
}

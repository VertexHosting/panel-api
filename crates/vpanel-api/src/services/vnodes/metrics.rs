use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Explicit wire types keep additional upstream fields (e.g. bridge configuration)
// outside the panel response. Missing readings and measured zero are distinct.
#[derive(Clone, Deserialize, Serialize)]
pub struct HostSample {
    pub sampled_at_ms: u64,
    pub host: Host,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Host {
    pub cpu: Cpu,
    pub memory: Space,
    pub storage: Storage,
    pub uptime_seconds: Option<u64>,
    pub load: Option<Load>,
    pub load_average: Option<[f64; 3]>,
    pub network: Option<BTreeMap<String, Traffic>>,
    pub instances: Option<Inventory>,
    pub provisioning: Option<Capacity>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Load {
    pub score: u8,
    cpu: u8,
    memory: u8,
    disk: u8,
}

impl Load {
    pub fn valid(&self) -> bool {
        [self.score, self.cpu, self.memory, self.disk]
            .into_iter()
            .all(|value| value <= 100)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Cpu {
    model: Option<String>,
    pub(super) architecture: String,
    physical_cores: Option<u64>,
    logical_cores: Option<u64>,
    pub utilization_percent: Option<f64>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Space {
    pub total_bytes: Option<u64>,
    pub used_bytes: Option<u64>,
    available_bytes: Option<u64>,
}

impl Space {
    pub fn percent(&self) -> Option<f64> {
        let total = self.total_bytes.filter(|value| *value > 0)?;
        Some(100.0 * self.used_bytes? as f64 / total as f64)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Storage {
    pool: String,
    pub pool_used_bytes: Option<u64>,
    pub pool_sampled_at_ms: Option<u64>,
    #[serde(flatten)]
    pub space: Space,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Traffic {
    received_bytes_total: u64,
    transmitted_bytes_total: u64,
    received_bytes_per_second: Option<f64>,
    transmitted_bytes_per_second: Option<f64>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Inventory {
    total: u64,
    running: u64,
    pub unknown: u64,
    allocated: Resources,
    usage: Resources,
    missing_limits: Counts,
    measured: Counts,
}

impl Inventory {
    // vNode aggregates guest root disks on the configured pool. The pool's
    // filesystem counters can include unrelated files on directory backends.
    pub fn pool_disk_bytes(&self) -> Option<u64> {
        if self.total == 0 {
            Some(0)
        } else {
            self.usage.disk_bytes
        }
    }

    pub fn partial_disk_usage(&self) -> bool {
        self.measured.disk < self.total
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Counts {
    cpu: u64,
    memory: u64,
    disk: u64,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Resources {
    cpu_cores: Option<f64>,
    memory_bytes: Option<u64>,
    disk_bytes: Option<u64>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Capacity {
    #[serde(flatten)]
    resources: Resources,
    limits_complete: bool,
}

impl Capacity {
    pub(super) fn fits(&self, cores: u32, memory_mib: u32, disk_mib: u32) -> bool {
        let free = &self.resources;
        self.limits_complete
            && free.cpu_cores.is_some_and(|n| n >= f64::from(cores))
            && free
                .memory_bytes
                .is_some_and(|n| n >= u64::from(memory_mib) * 1_048_576)
            && free
                .disk_bytes
                .is_some_and(|n| n >= u64::from(disk_mib) * 1_048_576)
    }
}

#[derive(Deserialize, Serialize)]
pub struct GuestSample {
    sampled_at_ms: u64,
    instances: BTreeMap<String, Guest>,
    #[serde(skip_deserializing, skip_serializing_if = "BTreeMap::is_empty")]
    pub registrations: BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize)]
struct Guest {
    status: Option<String>,
    kind: Option<String>,
    uptime_seconds: Option<u64>,
    cpu_limit_cores: Option<u64>,
    cpu_usage_ns_total: Option<u64>,
    cpu_percent: Option<f64>,
    memory_used_bytes: Option<u64>,
    memory_limit_bytes: Option<u64>,
    disk_pool: Option<String>,
    disk_used_bytes: Option<u64>,
    disk_limit_bytes: Option<u64>,
    disk_io: Option<BTreeMap<String, DiskIo>>,
    network: Option<BTreeMap<String, Traffic>>,
}

#[derive(Deserialize, Serialize)]
struct DiskIo {
    read_bytes_total: Option<u64>,
    written_bytes_total: Option<u64>,
}

#[derive(Deserialize, Serialize)]
pub struct Pools {
    pub(super) ip_pools: Vec<AddressPool>,
    pub(super) port_pools: Vec<PortPool>,
}

#[derive(Deserialize, Serialize)]
struct AddressRange {
    first: std::net::IpAddr,
    last: std::net::IpAddr,
}

#[derive(Deserialize, Serialize)]
pub struct AddressPool {
    #[serde(default)]
    addresses: Vec<AddressRange>,
    #[serde(default)]
    reserved: Vec<AddressRange>,
    name: String,
    network: String,
    public: bool,
    assigned: u64,
    available: String,
}

impl AddressPool {
    // vNode's automatic IPv4 pool is private and named after its managed bridge.
    pub(super) fn automatic_bridge(&self) -> Option<(&str, bool)> {
        (!self.public
            && self.name == self.network
            && self.addresses.iter().any(|range| range.first.is_ipv4()))
        .then(|| {
            (
                self.network.as_str(),
                self.available.parse::<u64>().is_ok_and(|n| n > 0),
            )
        })
    }
}

#[derive(Deserialize, Serialize)]
pub struct PortPool {
    #[serde(default)]
    ports: Vec<PortRange>,
    #[serde(default)]
    reserved: Vec<PortRange>,
    pub(super) name: String,
    pub(super) network: String,
    pub(super) protocol: String,
    pub(super) listen_address: String,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub(super) public_address: Option<String>,
    assigned: u64,
    available_count: u64,
    available: Vec<PortRange>,
}

impl PortPool {
    pub(super) fn free_ports(&self) -> impl Iterator<Item = u16> + '_ {
        self.available
            .iter()
            .flat_map(|range| range.start..=range.end)
    }

    pub(super) fn available(&self, first: u16, last: u16) -> bool {
        self.available
            .iter()
            .any(|range| range.start <= first && range.end >= last)
    }
}

#[derive(Deserialize, Serialize)]
struct PortRange {
    start: u16,
    end: u16,
}

#[derive(Deserialize, Serialize)]
pub struct Bridge {
    name: String,
    owned: bool,
    state: String,
    network: Option<Network>,
}

impl Bridge {
    pub(super) fn can_attach(&self, name: &str) -> bool {
        self.name == name
            && self.owned
            && self.state == "applied"
            && self
                .network
                .as_ref()
                .is_some_and(|network| network.kind == "bridge" && network.managed)
    }
}

#[derive(Deserialize, Serialize)]
struct Network {
    #[serde(rename = "type")]
    kind: String,
    managed: bool,
    description: String,
    #[serde(default, rename(deserialize = "config", serialize = "addressing"))]
    addressing: Addressing,
}

// Expose the fields needed to choose pool ranges without forwarding Incus config.
#[derive(Default, Deserialize, Serialize)]
struct Addressing {
    #[serde(rename(deserialize = "dns.mode"))]
    dns_mode: Option<String>,
    #[serde(rename(deserialize = "dns.domain"))]
    dns_domain: Option<String>,
    #[serde(rename(deserialize = "dns.nameservers"))]
    dns_nameservers: Option<String>,
    #[serde(rename(deserialize = "ipv6.dhcp"))]
    dhcp6_enabled: Option<String>,
    #[serde(rename(deserialize = "ipv4.dhcp"))]
    dhcp4_enabled: Option<String>,
    #[serde(rename(deserialize = "ipv4.address"))]
    ipv4: Option<String>,
    #[serde(rename(deserialize = "ipv6.address"))]
    ipv6: Option<String>,
    #[serde(rename(deserialize = "ipv4.dhcp.ranges"))]
    dhcp4: Option<String>,
    #[serde(rename(deserialize = "ipv6.dhcp.ranges"))]
    dhcp6: Option<String>,
    #[serde(rename(deserialize = "ipv4.nat"))]
    nat4: Option<String>,
    #[serde(rename(deserialize = "ipv6.nat"))]
    nat6: Option<String>,
}

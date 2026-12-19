use super::{
    VNodeService,
    metrics::{Bridge, GuestSample, HostSample, Pools},
    transport::Failure,
};
use crate::{db::vnodes::credentials, services::context::Error};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex, Semaphore},
    task::JoinSet,
};

const HISTORY: usize = 120;
const REFRESH: Duration = Duration::from_secs(30);
const REUSE: Duration = Duration::from_secs(4);

#[derive(Clone, Serialize)]
pub struct Health {
    checked_at: DateTime<Utc>,
    status: &'static str,
    ping_ms: Option<u64>,
    api_ms: Option<u64>,
    ping_error: Option<Failure>,
    api_error: Option<Failure>,
    sampled_at_ms: Option<u64>,
    inventory_available: bool,
    storage_available: bool,
}

#[derive(Clone, Serialize)]
struct Reading {
    checked_at: DateTime<Utc>,
    sampled_at_ms: Option<u64>,
    status: &'static str,
    load_score: Option<u8>,
    cpu: Option<f64>,
    memory: Option<f64>,
    storage: Option<f64>,
    pool_used_bytes: Option<u64>,
    pool_disk_bytes: Option<u64>,
    pool_disk_partial: bool,
}

#[derive(Serialize)]
pub struct Report {
    pub health: Health,
    load_offset: i16,
    placement_score: Option<u8>,
    sample: Option<HostSample>,
    history: VecDeque<Reading>,
}

#[derive(Clone)]
pub struct NodeSummary {
    pub health: Health,
    pub load_score: Option<u8>,
}

// Offset only affects placement. A missing reading must stay unavailable.
pub fn placement_score(load: Option<u8>, offset: i16, paused: bool) -> Option<u8> {
    if paused {
        return None;
    }
    Some((i16::from(load?) + offset).clamp(0, 100) as u8)
}

struct Snapshot {
    fetched: Instant,
    health: Health,
    sample: Option<HostSample>,
}

impl Snapshot {
    fn load_score(&self) -> Option<u8> {
        Some(self.sample.as_ref()?.host.load.as_ref()?.score)
    }
}

#[derive(Default)]
struct Entry {
    revision: [u8; 32],
    latest: Option<Snapshot>,
    history: VecDeque<Reading>,
}

#[derive(Clone)]
pub(super) struct Monitor {
    nodes: Arc<Mutex<HashMap<i64, Arc<Mutex<Entry>>>>>,
    summaries: Arc<Mutex<HashMap<i64, NodeSummary>>>,
    pub(super) slots: Arc<Semaphore>,
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            nodes: Arc::default(),
            summaries: Arc::default(),
            slots: Arc::new(Semaphore::new(24)),
        }
    }
}

impl VNodeService {
    pub async fn monitor_nodes(self) {
        let mut timer = tokio::time::interval(REFRESH);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            timer.tick().await;
            if let Err(error) = self.sweep().await {
                tracing::warn!(%error, "Could not enumerate vNodes for monitoring");
            }
        }
    }

    async fn sweep(&self) -> Result<(), Error> {
        let mut active = HashSet::new();
        let mut after = None;
        let mut jobs = JoinSet::new();
        loop {
            let rows = credentials::ids(self.context.pool(), after).await?;
            if rows.is_empty() {
                break;
            }

            for id in rows {
                if jobs.len() >= 12 {
                    jobs.join_next().await;
                }
                active.insert(id);
                after = Some(id);
                let service = self.clone();
                jobs.spawn(async move {
                    if let Err(error) = service.observe(id, |_, _, _| ()).await {
                        tracing::warn!(id, %error, "vNode sample failed");
                    }
                });
            }
        }
        while jobs.join_next().await.is_some() {}
        self.monitor
            .summaries
            .lock()
            .await
            .retain(|id, _| active.contains(id));
        self.monitor
            .nodes
            .lock()
            .await
            .retain(|id, _| active.contains(id));
        Ok(())
    }

    pub async fn last_summary(&self, id: i64, updated_at: DateTime<Utc>) -> Option<NodeSummary> {
        let mut summary = self.monitor.summaries.lock().await.get(&id)?.clone();
        let health = &mut summary.health;
        if health.checked_at < updated_at {
            return None;
        }
        let now = Utc::now();
        if (now - health.checked_at).num_seconds() > 90
            || health
                .sampled_at_ms
                .is_some_and(|ms| ms.abs_diff(now.timestamp_millis() as u64) > 90_000)
        {
            health.status = "stale";
            summary.load_score = None;
        }
        Some(summary)
    }

    pub async fn report(&self, id: i64) -> Result<Report, Error> {
        self.observe(id, |latest, history, target| Report {
            health: latest.health.clone(),
            load_offset: target.load_offset,
            placement_score: placement_score(
                latest.load_score(),
                target.load_offset,
                target.placement_paused,
            ),
            sample: latest.sample.clone(),
            history: history.clone(),
        })
        .await
    }

    pub async fn health(&self, id: i64) -> Result<Health, Error> {
        self.observe(id, |latest, _, _| latest.health.clone()).await
    }

    async fn observe<T>(
        &self,
        id: i64,
        select: impl FnOnce(&Snapshot, &VecDeque<Reading>, &credentials::MonitoringTarget) -> T,
    ) -> Result<T, Error> {
        let slot = self
            .monitor
            .nodes
            .lock()
            .await
            .entry(id)
            .or_default()
            .clone();
        let mut entry = slot.lock().await;
        // Fetch credentials after waiting for any earlier probe or key rotation.
        let target = credentials::monitoring_target(self.context.pool(), id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;
        let row = &target.credentials;
        // A rotated key or changed destination must never inherit an old "online" result.
        let revision: [u8; 32] = Sha256::digest(&row.api_token_encrypted).into();
        if entry.revision != revision {
            *entry = Entry {
                revision,
                ..Default::default()
            };
        }

        if entry
            .latest
            .as_ref()
            .is_none_or(|value| value.fetched.elapsed() >= REUSE)
        {
            let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
            let snapshot = self.probe(row).await?;
            let health = &snapshot.health;
            let host = snapshot.sample.as_ref().map(|sample| &sample.host);
            let inventory = host.and_then(|host| host.instances.as_ref());
            let load_score = snapshot.load_score();

            if entry.history.len() >= HISTORY {
                entry.history.pop_front();
            }
            entry.history.push_back(Reading {
                checked_at: health.checked_at,
                sampled_at_ms: health.sampled_at_ms,
                status: health.status,
                load_score,
                cpu: host.and_then(|h| h.cpu.utilization_percent),
                memory: host.and_then(|h| h.memory.percent()),
                storage: host.and_then(|h| h.storage.space.percent()),
                pool_used_bytes: host.and_then(|h| h.storage.pool_used_bytes),
                pool_disk_bytes: inventory.and_then(|i| i.pool_disk_bytes()),
                pool_disk_partial: inventory.is_some_and(|i| i.partial_disk_usage()),
            });
            self.monitor.summaries.lock().await.insert(
                row.id,
                NodeSummary {
                    health: health.clone(),
                    load_score,
                },
            );
            entry.latest = Some(snapshot);
        }

        let latest = entry.latest.as_ref().ok_or(Error::Busy)?;
        Ok(select(latest, &entry.history, &target))
    }

    pub(super) async fn placement_sample(
        &self,
        id: i64,
        previous: Option<&str>,
    ) -> Result<Option<HostSample>, Error> {
        let Some(remote) = previous else {
            return self
                .observe(id, |latest, _, target| {
                    if target.placement_paused || latest.health.status != "online" {
                        return None;
                    }
                    latest.sample.clone()
                })
                .await;
        };

        // During creation the guest can appear before its named ports are
        // assigned. Wait for both, then read capacity newer than the guest.
        if !super::instances::valid_id(remote) {
            return Ok(None);
        }
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
        let row = self.credentials(id).await?;
        let connection = self.connect(&row).await?;
        let stats = format!("/instances/{remote}/stats");
        let networking = format!("/instances/{remote}/networking");
        let (guest, network) = tokio::try_join!(
            connection.get::<serde_json::Value>(&stats),
            connection.get::<serde_json::Value>(&networking),
        )?;
        let Some(minimum) = guest["sampled_at_ms"].as_u64() else {
            return Ok(None);
        };
        if guest["id"] != remote
            || !guest["instance"]["status"].is_string()
            || network["creation"] != "applied"
        {
            return Ok(None);
        }
        let fresh = self.probe(&row).await?;
        Ok(fresh
            .sample
            .filter(|sample| fresh.health.status == "online" && sample.sampled_at_ms >= minimum))
    }

    async fn probe(&self, row: &credentials::Credentials) -> Result<Snapshot, Error> {
        let checked_at = Utc::now();
        let (ping, api) = match self.connect(row).await {
            Ok(connection) => tokio::join!(
                timed(connection.ping()),
                timed(connection.get::<HostSample>("/host/stats")),
            ),
            Err(Error::Remote(error)) => (Err(error), Err(error)),
            Err(error) => return Err(error),
        };

        let ping_error = ping.as_ref().err().copied();
        let api_error = api.as_ref().err().copied();
        let api_ms = api.as_ref().ok().map(|(ms, _)| *ms);
        let mut sample = api.ok().map(|(_, sample)| sample);
        let host = sample.as_ref().map(|sample| &sample.host);
        let inventory_available = host.is_some_and(|h| h.instances.is_some());
        let storage_available = host.is_some_and(|h| h.storage.space.total_bytes.is_some());
        let sampled_at_ms = sample.as_ref().map(|sample| sample.sampled_at_ms);
        let status = match api_error {
            Some(Failure::Unauthorized) => "unauthorized",
            Some(Failure::Connection | Failure::Timeout | Failure::Dns) if ping.is_err() => {
                "offline"
            }
            Some(_) => "degraded",
            None if sampled_at_ms
                .is_some_and(|ms| ms.abs_diff(checked_at.timestamp_millis() as u64) > 90_000) =>
            {
                "stale"
            }
            None if !inventory_available
                || !storage_available
                || host.is_some_and(|h| h.instances.as_ref().is_some_and(|i| i.unknown > 0)) =>
            {
                "degraded"
            }
            None => "online",
        };

        if let Some(sample) = &mut sample {
            let load = &mut sample.host.load;
            if status != "online" || load.as_ref().is_some_and(|l| !l.valid()) {
                *load = None;
            }
        }
        let health = Health {
            checked_at,
            status,
            ping_ms: ping.ok().map(|(ms, _)| ms),
            api_ms,
            ping_error,
            api_error,
            sampled_at_ms,
            inventory_available,
            storage_available,
        };
        Ok(Snapshot {
            fetched: Instant::now(),
            health,
            sample,
        })
    }

    pub async fn guests(&self, id: i64, include_registrations: bool) -> Result<GuestSample, Error> {
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
        let connection = self.connect(&self.credentials(id).await?).await?;
        let mut sample: GuestSample = connection.get("/instances/stats").await?;
        if include_registrations {
            sample.registrations = crate::db::instances::registrations(self.context.pool(), id)
                .await?
                .into_iter()
                .collect();
        }
        Ok(sample)
    }

    pub async fn pools(&self, id: i64) -> Result<Pools, Error> {
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
        let connection = self.connect(&self.credentials(id).await?).await?;
        let mut pools: Pools = connection.get("/networking/capacity").await?;
        self.apply_pool_aliases(id, &mut pools.port_pools).await?;
        Ok(pools)
    }

    pub async fn bridges(&self, id: i64) -> Result<Vec<Bridge>, Error> {
        let _permit = self.monitor.slots.try_acquire().map_err(|_| Error::Busy)?;
        let connection = self.connect(&self.credentials(id).await?).await?;
        Ok(connection.get("/networks").await?)
    }
}

async fn timed<T>(
    operation: impl Future<Output = Result<T, Failure>>,
) -> Result<(u64, T), Failure> {
    let start = Instant::now();
    let data = operation.await?;
    Ok((start.elapsed().as_millis() as u64, data))
}

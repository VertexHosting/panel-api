use super::{
    VNodeService,
    metrics::{Bridge, GuestSample, HostSample, Pools},
    transport::Failure,
};
use crate::{db::vnodes::credentials, services::inventory::Error};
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
    sample: Option<HostSample>,
    history: VecDeque<Reading>,
}

struct Snapshot {
    fetched: Instant,
    health: Health,
    sample: Option<HostSample>,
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
    summaries: Arc<Mutex<HashMap<i64, Health>>>,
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
            let rows = credentials::ids(self.inventory.pool(), after).await?;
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
                    if let Err(error) = service.observe(id, |_, _| ()).await {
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

    pub async fn last_health(&self, id: i64, updated_at: DateTime<Utc>) -> Option<Health> {
        let mut health = self.monitor.summaries.lock().await.get(&id)?.clone();
        if health.checked_at < updated_at {
            return None;
        }
        if (Utc::now() - health.checked_at).num_seconds() > 90 {
            health.status = "stale";
        }
        Some(health)
    }

    pub async fn report(&self, id: i64) -> Result<Report, Error> {
        self.observe(id, |latest, history| Report {
            health: latest.health.clone(),
            sample: latest.sample.clone(),
            history: history.clone(),
        })
        .await
    }

    pub async fn health(&self, id: i64) -> Result<Health, Error> {
        self.observe(id, |latest, _| latest.health.clone()).await
    }

    async fn observe<T>(
        &self,
        id: i64,
        select: impl FnOnce(&Snapshot, &VecDeque<Reading>) -> T,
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
        let row = self.credentials(id).await?;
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
            let snapshot = self.probe(&row).await?;
            let health = &snapshot.health;
            let host = snapshot.sample.as_ref().map(|sample| &sample.host);
            let inventory = host.and_then(|host| host.instances.as_ref());

            if entry.history.len() >= HISTORY {
                entry.history.pop_front();
            }
            entry.history.push_back(Reading {
                checked_at: health.checked_at,
                sampled_at_ms: health.sampled_at_ms,
                status: health.status,
                cpu: host.and_then(|h| h.cpu.utilization_percent),
                memory: host.and_then(|h| h.memory.percent()),
                storage: host.and_then(|h| h.storage.space.percent()),
                pool_used_bytes: host.and_then(|h| h.storage.pool_used_bytes),
                pool_disk_bytes: inventory.and_then(|i| i.pool_disk_bytes()),
                pool_disk_partial: inventory.is_some_and(|i| i.partial_disk_usage()),
            });
            self.monitor
                .summaries
                .lock()
                .await
                .insert(row.id, health.clone());
            entry.latest = Some(snapshot);
        }

        let latest = entry.latest.as_ref().ok_or(Error::Busy)?;
        Ok(select(latest, &entry.history))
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
        let sample = api.ok().map(|(_, sample)| sample);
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
            sample.registrations = crate::db::instances::registrations(self.inventory.pool(), id)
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

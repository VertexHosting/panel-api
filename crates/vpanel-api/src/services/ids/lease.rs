use super::{IdError, IdService, generator::Generator};
use crate::db::worker_ids;
use sqlx::PgPool;
use std::time::{Duration, Instant};
use tokio::{sync::watch, task::JoinHandle, time::timeout};

const LEASE_DURATION: Duration = Duration::from_secs(60);

const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

const REFRESH_INTERVAL: Duration = Duration::from_secs(20);

/// Owns the heartbeat. Dropping it immediately disables all generator clones.
pub struct WorkerLease {
    ids: IdService,
    pool: PgPool,
    worker_id: i16,
    owner_id: String,
    heartbeat: JoinHandle<()>,
    lost: watch::Receiver<bool>,
}

impl WorkerLease {
    pub(super) async fn acquire(pool: PgPool) -> Result<(IdService, Self), IdError> {
        // 1. Claim a worker. Start the deadline before the query to include latency.
        let started = Instant::now();
        let claim = timeout(QUERY_TIMEOUT, worker_ids::acquire_worker_id(&pool))
            .await
            .map_err(|_| IdError::Timeout)??;

        let claim = claim.ok_or(IdError::Exhausted)?;

        // 2. Initialize the generator from the database's reserved timestamp window.
        let generator = Generator::new(
            claim.worker_id,
            claim.start_ms,
            claim.reserved_until_ms,
            started + LEASE_DURATION,
        );

        let ids = IdService::new(generator);

        // 3. Start one heartbeat for all service clones.
        let (lost_sender, lost_receiver) = watch::channel(false);

        let heartbeat = tokio::spawn(run_heartbeat(
            pool.clone(),
            ids.clone(),
            claim.worker_id,
            claim.owner_id.clone(),
            lost_sender,
        ));

        let lease = Self {
            ids: ids.clone(),
            pool,
            worker_id: claim.worker_id,
            owner_id: claim.owner_id,
            heartbeat,
            lost: lost_receiver,
        };

        tracing::info!(
            worker_id = lease.worker_id,
            "Snowflake worker lease acquired"
        );

        Ok((ids, lease))
    }

    /// Sender closure also means the heartbeat is no longer running.
    pub fn wait_for_loss(&self) -> impl Future<Output = ()> + Send + use<> {
        let ids = self.ids.clone();
        let mut lost = self.lost.clone();

        async move {
            let _ = lost.wait_for(|lost| *lost).await;
            ids.invalidate();
        }
    }

    pub fn has_lost(&self) -> bool {
        *self.lost.borrow() || self.lost.has_changed().is_err()
    }

    pub async fn release(&mut self) -> Result<(), IdError> {
        // Stop local generation before releasing database ownership.
        self.ids.invalidate();
        self.heartbeat.abort();

        let _ = (&mut self.heartbeat).await;

        timeout(
            QUERY_TIMEOUT,
            worker_ids::release_worker_id(&self.pool, self.worker_id, &self.owner_id),
        )
        .await
        .map_err(|_| IdError::Timeout)??;

        Ok(())
    }
}

impl Drop for WorkerLease {
    fn drop(&mut self) {
        self.ids.invalidate();
        self.heartbeat.abort();

        // Unreleased database leases expire naturally; reservations remain intact.
    }
}

async fn run_heartbeat(
    pool: PgPool,
    ids: IdService,
    worker_id: i16,
    owner_id: String,
    lost: watch::Sender<bool>,
) {
    loop {
        tokio::time::sleep(REFRESH_INTERVAL).await;

        if let Err(error) = renew(&pool, &ids, worker_id, &owner_id).await {
            ids.invalidate();

            tracing::error!(%error, worker_id, "Snowflake worker lease lost");
            let _ = lost.send(true);

            return;
        }
    }
}

async fn renew(
    pool: &PgPool,
    ids: &IdService,
    worker_id: i16,
    owner_id: &str,
) -> Result<(), IdError> {
    let started = Instant::now();
    let reservation = timeout(
        QUERY_TIMEOUT,
        worker_ids::renew_worker_id(pool, worker_id, owner_id),
    )
    .await
    .map_err(|_| IdError::Timeout)??;

    let reserved_until_ms = reservation.ok_or(IdError::LeaseLost)?;

    ids.renew_reservation(reserved_until_ms, started + LEASE_DURATION)
}

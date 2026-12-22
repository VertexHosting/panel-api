use crate::db;
use sqlx::PgPool;
use std::time::Duration;
use tokio::time::timeout;

const READINESS_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct HealthService {
    pool: PgPool,
}

impl HealthService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn check_readiness(&self) -> bool {
        match timeout(READINESS_TIMEOUT, db::ping(&self.pool)).await {
            Ok(Ok(())) => return true,

            Ok(Err(error)) => tracing::warn!(%error, "PostgreSQL check failed"),
            Err(_) => tracing::warn!("PostgreSQL check timed out"),
        }

        false
    }
}

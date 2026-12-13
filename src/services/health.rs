use crate::db;
use sqlx::PgPool;
use std::time::Duration;

#[derive(Clone)]
pub struct HealthService {
    pub pool: PgPool,
}

impl HealthService {
    pub async fn ready(&self) -> bool {
        match tokio::time::timeout(Duration::from_secs(2), db::ping(&self.pool)).await {
            Ok(Ok(())) => return true,
            Ok(Err(error)) => tracing::warn!(%error, "PostgreSQL check failed"),
            Err(_) => tracing::warn!("PostgreSQL check timed out"),
        }
        false
    }
}

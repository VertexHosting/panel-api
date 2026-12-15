use crate::{db, security::tokens, services::error::Error};
use sqlx::PgPool;

#[derive(Clone)]
pub struct RateLimitService {
    pool: PgPool,
}

impl RateLimitService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn check(
        &self,
        scope: &str,
        identity: &str,
        maximum: i32,
        window_seconds: i32,
    ) -> Result<(), Error> {
        let key = tokens::digest(format!("{scope}\0{identity}").as_bytes());
        let allowed = db::rate_limits::consume(&self.pool, &key, maximum, window_seconds).await?;

        if !allowed {
            return Err(Error::RateLimited);
        }

        Ok(())
    }
}

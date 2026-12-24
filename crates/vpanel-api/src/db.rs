pub mod api_keys;
pub mod audit;
pub mod blueprints;
pub mod extensions;
pub mod instances;
pub mod migrations;
pub mod panel_api_keys;
pub mod panel_config;
pub mod panel_settings;
pub mod rate_limits;
pub mod roles;
pub mod sessions;
pub mod themes;
pub mod users;
pub mod verification_tokens;
pub mod vnode_locations;
pub mod vnodes;
pub mod webhooks;
pub mod worker_ids;
pub mod workspaces;

use crate::{
    config::Config,
    error::{AppError, Result},
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;

const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

pub type Transaction<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

pub async fn connect(config: &Config) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(config.db_max_connections.get())
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect(&config.database_url)
        .await
        .map_err(AppError::Database)?;

    Ok(pool)
}

pub async fn ping(pool: &PgPool) -> std::result::Result<(), sqlx::Error> {
    sqlx::query("SELECT 1").execute(pool).await?;

    Ok(())
}

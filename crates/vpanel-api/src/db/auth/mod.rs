pub mod admin;
pub mod api_keys;
pub mod panel_api_keys;
pub mod sessions;
pub mod users;
pub mod verification;

use sqlx::{PgPool, Postgres, Transaction};

pub type TransactionHandle<'a> = Transaction<'a, Postgres>;

pub async fn begin(pool: &PgPool) -> Result<TransactionHandle<'_>, sqlx::Error> {
    pool.begin().await
}

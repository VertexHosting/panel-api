use super::Transaction;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::HashMap;

const MIGRATIONS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/migrations.rs"));

const MIGRATION_LOCK: i64 = i64::from_be_bytes(*b"VPANMIGR");

#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    #[error("Could not manage migration history: {0}")]
    History(#[from] sqlx::Error),

    #[error("Migration {id} failed: {source}")]
    Apply {
        id: &'static str,
        #[source]
        source: sqlx::Error,
    },
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), MigrationError> {
    let mut transaction = pool.begin().await?;
    let history = load_history(&mut transaction).await?;
    let mut applied = 0;

    for &(id, sql) in MIGRATIONS {
        let checksum = hex::encode(Sha256::digest(sql.as_bytes()));

        if let Some(previous) = history.get(id) {
            if previous != &checksum {
                tracing::warn!(
                    id,
                    "Previously applied migration has changed, skipping replay"
                );
            }
            continue;
        }

        tracing::info!(id, "Applying database migration");
        apply(&mut transaction, id, sql, &checksum)
            .await
            .map_err(|source| MigrationError::Apply { id, source })?;
        applied += 1;
    }

    transaction.commit().await?;
    tracing::info!(applied, "Database migrations complete");

    Ok(())
}

async fn load_history(
    transaction: &mut Transaction<'_>,
) -> Result<HashMap<String, String>, sqlx::Error> {
    // Serialize API replicas before even the first creation of dbox's history table.
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(MIGRATION_LOCK)
        .execute(&mut **transaction)
        .await?;

    // Even CREATE TABLE IF NOT EXISTS needs schema creation privileges.
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('schema_migrations') IS NOT NULL")
        .fetch_one(&mut **transaction)
        .await?;

    if !exists {
        sqlx::query(
            "CREATE TABLE schema_migrations (
                id TEXT NOT NULL PRIMARY KEY,
                checksum TEXT NOT NULL,
                created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&mut **transaction)
        .await?;

        return Ok(HashMap::new());
    }

    let rows = sqlx::query_as("SELECT id, checksum FROM schema_migrations")
        .fetch_all(&mut **transaction)
        .await?;

    Ok(rows.into_iter().collect())
}

async fn apply(
    transaction: &mut Transaction<'_>,
    id: &str,
    sql: &'static str,
    checksum: &str,
) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(sql).execute(&mut **transaction).await?;

    sqlx::query("INSERT INTO schema_migrations (id, checksum) VALUES ($1, $2)")
        .bind(id)
        .bind(checksum)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

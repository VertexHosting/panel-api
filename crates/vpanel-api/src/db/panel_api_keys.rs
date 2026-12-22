use super::api_keys::{ApiKey, NewKey};
use crate::db::Transaction;
use sqlx::PgPool;

#[derive(Clone, sqlx::FromRow)]
pub struct Grant {
    pub id: i64,
    pub permissions: String,
}

pub async fn authenticate_panel_api_key(
    pool: &PgPool,
    hash: &[u8],
) -> Result<Option<Grant>, sqlx::Error> {
    sqlx::query_as(
        "WITH active AS MATERIALIZED (
             SELECT id, permissions, last_used_at FROM panel_api_keys
             WHERE token_hash = $1 AND expires_at > NOW()
         ), touched AS (
             UPDATE panel_api_keys SET last_used_at = NOW()
             WHERE id IN (SELECT id FROM active)
               AND (last_used_at IS NULL OR last_used_at < NOW() - INTERVAL '1 minute')
         )
         SELECT id, permissions FROM active",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
}

pub async fn get_active_panel_api_key(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Grant>, sqlx::Error> {
    sqlx::query_as("SELECT id, permissions FROM panel_api_keys WHERE id = $1 AND expires_at > clock_timestamp()")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

pub async fn list_panel_api_keys(pool: &PgPool) -> Result<Vec<ApiKey>, sqlx::Error> {
    sqlx::query_as(
        "SELECT k.id::text, k.name, k.prefix, k.permissions, '0' AS instance_permissions,
                k.created_at, k.last_used_at, k.expires_at, u.name AS creator
         FROM panel_api_keys k
         LEFT JOIN users u ON u.id = k.created_by AND u.deleted_at IS NULL
         WHERE k.expires_at > NOW() ORDER BY k.created_at DESC",
    )
    .fetch_all(pool)
    .await
}

// Panel key mutations are serialized with the access lock across API replicas.
pub async fn create_panel_api_key(
    tx: &mut Transaction<'_>,
    key: NewKey<'_>,
) -> Result<Option<ApiKey>, sqlx::Error> {
    sqlx::query("DELETE FROM panel_api_keys WHERE expires_at <= NOW()")
        .execute(&mut **tx)
        .await?;
    sqlx::query_as(
        "INSERT INTO panel_api_keys (id, created_by, name, prefix, token_hash, permissions, expires_at)
         SELECT $1, $2, $3, $4, $5, $6, NOW() + make_interval(days => $7)
         WHERE (SELECT count(*) FROM panel_api_keys) < 100
         RETURNING id::text, name, prefix, permissions, '0' AS instance_permissions,
                   created_at, last_used_at, expires_at,
                   (SELECT u.name FROM users u WHERE u.id = $2) AS creator",
    )
    .bind(key.id)
    .bind(key.user)
    .bind(key.name)
    .bind(key.prefix)
    .bind(key.hash)
    .bind(key.permissions)
    .bind(key.days)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn revoke_panel_api_key(tx: &mut Transaction<'_>, id: i64) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM panel_api_keys WHERE id=$1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(result.rows_affected() == 1)
}

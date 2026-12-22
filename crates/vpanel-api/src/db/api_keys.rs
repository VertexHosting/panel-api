use crate::db::Transaction;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;

#[derive(sqlx::FromRow, Serialize)]
pub struct ApiKey {
    pub id: String,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    creator: Option<String>,
    name: String,
    prefix: String,
    pub permissions: String,
    pub instance_permissions: String,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
    expires_at: DateTime<Utc>,
}

pub struct NewKey<'a> {
    pub id: i64,
    pub user: i64,
    pub name: &'a str,
    pub prefix: &'a str,
    pub hash: &'a [u8],
    pub permissions: String,
    pub instance_permissions: String,
    pub days: i32,
}

pub async fn list_api_keys(pool: &PgPool, user: i64) -> Result<Vec<ApiKey>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id::text AS id, api_key_name AS name, api_key_prefix AS prefix,
                key_permissions AS permissions, key_instance_permissions AS instance_permissions,
                created_at, NULLIF(last_used_at, created_at) AS last_used_at, expires_at
         FROM session_tokens
         WHERE user_id = $1 AND api_key_name IS NOT NULL AND expires_at > NOW()
         ORDER BY created_at DESC",
    )
    .bind(user)
    .fetch_all(pool)
    .await
}

// The caller holds the account lock. Expired keys cannot be reactivated.
pub async fn create_api_key(
    tx: &mut Transaction<'_>,
    key: NewKey<'_>,
) -> Result<Option<ApiKey>, sqlx::Error> {
    sqlx::query(
        "DELETE FROM session_tokens
         WHERE user_id = $1 AND api_key_name IS NOT NULL AND expires_at <= NOW()",
    )
    .bind(key.user)
    .execute(&mut **tx)
    .await?;
    sqlx::query_as(
        "INSERT INTO session_tokens (id, user_id, api_key_name, api_key_prefix, token_hash,
                                    key_permissions, key_instance_permissions, expires_at)
         SELECT $1, $2, $3, $4, $5, $6, $7, NOW() + make_interval(days => $8)
         WHERE (SELECT count(*) FROM session_tokens WHERE user_id = $2 AND api_key_name IS NOT NULL) < 20
         RETURNING id::text AS id, api_key_name AS name, api_key_prefix AS prefix,
                   key_permissions AS permissions, key_instance_permissions AS instance_permissions,
                   created_at, NULL::timestamptz AS last_used_at, expires_at",
    )
    .bind(key.id)
    .bind(key.user)
    .bind(key.name)
    .bind(key.prefix)
    .bind(key.hash)
    .bind(key.permissions)
    .bind(key.instance_permissions)
    .bind(key.days)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn revoke_api_key(
    tx: &mut Transaction<'_>,
    user: i64,
    id: i64,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM session_tokens WHERE user_id = $1 AND id = $2 AND api_key_name IS NOT NULL",
    )
    .bind(user)
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected() == 1)
}

use crate::db::Transaction;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;

pub struct Event {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub target_user_id: Option<i64>,
    pub role_id: Option<i64>,
    pub action: &'static str,
    pub metadata: Value,
}

#[derive(sqlx::FromRow)]
pub struct Record {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub target_user_id: Option<i64>,
    pub role_id: Option<i64>,
    pub action: String,
    pub metadata: String,
    pub created_at: DateTime<Utc>,
}

pub async fn record(transaction: &mut Transaction<'_>, event: Event) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO access_audit_log (id, actor_id, target_user_id, role_id, action, metadata)
        VALUES ($1, $2, $3, $4, $5, $6::text::jsonb)
        "#,
    )
    .bind(event.id)
    .bind(event.actor_id)
    .bind(event.target_user_id)
    .bind(event.role_id)
    .bind(event.action)
    .bind(event.metadata.to_string())
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn list(
    pool: &PgPool,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Record>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, actor_id, target_user_id, role_id, action, metadata::text AS metadata, created_at
        FROM access_audit_log WHERE $1::bigint IS NULL OR id < $1
        ORDER BY id DESC LIMIT $2
        "#,
    )
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
}

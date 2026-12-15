pub mod mutations;

use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres};

#[derive(sqlx::FromRow)]
pub struct Location {
    pub id: i64,
    pub label: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub slug: String,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn list(
    pool: &sqlx::PgPool,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Location>, sqlx::Error> {
    sqlx::query_as("SELECT id,
            label,
            description,
            color_hex,
            slug,
            created_by,
            created_at,
            updated_at FROM vnode_locations WHERE $1::bigint IS NULL OR id < $1 ORDER BY id DESC LIMIT $2")
        .bind(before).bind(limit).fetch_all(pool).await
}

pub async fn get<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
) -> Result<Option<Location>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,
            label,
            description,
            color_hex,
            slug,
            created_by,
            created_at,
            updated_at FROM vnode_locations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(executor)
    .await
}

pub async fn lock(
    transaction: &mut crate::db::Transaction<'_>,
    id: i64,
) -> Result<Option<Location>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,
            label,
            description,
            color_hex,
            slug,
            created_by,
            created_at,
            updated_at FROM vnode_locations WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **transaction)
    .await
}

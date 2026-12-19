pub mod aliases;
pub mod credentials;
pub mod mutations;
pub mod placement;

use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres};

#[derive(sqlx::FromRow)]
pub struct VNode {
    pub id: i64,
    pub location_id: i64,
    pub label: String,
    pub description: Option<String>,
    pub endpoint: String,
    pub maintenance_mode: bool,
    pub load_offset: i16,
    pub accepts_deployments: bool,
    pub location_accepts_deployments: bool,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn list(
    pool: &sqlx::PgPool,
    before: Option<i64>,
    limit: i64,
    location_id: Option<i64>,
    maintenance_mode: Option<bool>,
) -> Result<Vec<VNode>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,
            location_id,
            label,
            description,
            endpoint,
            maintenance_mode,
            load_offset,
            accepts_deployments,
            (SELECT accepts_deployments FROM vnode_locations WHERE id = vnodes.location_id)
                AS location_accepts_deployments,
            created_by,
            created_at,
            updated_at FROM vnodes
         WHERE ($1::bigint IS NULL OR id < $1)
             AND ($3::bigint IS NULL OR location_id = $3)
             AND ($4::boolean IS NULL OR maintenance_mode = $4)
         ORDER BY id DESC LIMIT $2",
    )
    .bind(before)
    .bind(limit)
    .bind(location_id)
    .bind(maintenance_mode)
    .fetch_all(pool)
    .await
}

pub async fn get<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
) -> Result<Option<VNode>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,
            location_id,
            label,
            description,
            endpoint,
            maintenance_mode,
            load_offset,
            accepts_deployments,
            (SELECT accepts_deployments FROM vnode_locations WHERE id = vnodes.location_id)
                AS location_accepts_deployments,
            created_by,
            created_at,
            updated_at FROM vnodes WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(executor)
    .await
}

pub async fn lock(
    transaction: &mut crate::db::Transaction<'_>,
    id: i64,
) -> Result<Option<VNode>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,
            location_id,
            label,
            description,
            endpoint,
            maintenance_mode,
            load_offset,
            accepts_deployments,
            (SELECT accepts_deployments FROM vnode_locations WHERE id = vnodes.location_id FOR SHARE)
                AS location_accepts_deployments,
            created_by,
            created_at,
            updated_at FROM vnodes WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **transaction)
    .await
}

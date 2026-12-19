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
    pub country_code: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub timezone: Option<String>,
    pub provider: Option<String>,
    pub datacenter: Option<String>,
    pub is_public: bool,
    pub accepts_deployments: bool,
    pub position: i32,
    // Both directories include a live eligibility hint for the placement picker.
    #[sqlx(default)]
    pub has_eligible_nodes: Option<bool>,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// Only these fields may be returned by the customer directory.
#[derive(sqlx::FromRow, serde::Serialize)]
pub struct PublicLocation {
    pub id: String,
    pub label: String,
    pub slug: String,
    pub country_code: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub timezone: Option<String>,
    pub position: i32,
    pub accepts_deployments: bool,
    pub has_eligible_nodes: bool,
}

pub async fn public_list(
    pool: &sqlx::PgPool,
    before: Option<i64>,
    limit: i64,
    country: Option<&str>,
    city: Option<&str>,
) -> Result<Vec<PublicLocation>, sqlx::Error> {
    sqlx::query_as(
        "SELECT l.id::text, l.label, l.slug, l.country_code, l.city, l.region,
                l.latitude, l.longitude, l.timezone, l.position, l.accepts_deployments,
                l.accepts_deployments AND EXISTS (
                    SELECT 1 FROM vnodes n WHERE n.location_id = l.id
                        AND n.accepts_deployments AND NOT n.maintenance_mode
                ) AS has_eligible_nodes
         FROM vnode_locations l
         WHERE l.is_public
           AND ($3::text IS NULL OR l.country_code = $3)
           AND ($4::text IS NULL OR lower(l.city) = lower($4))
           AND ($1::bigint IS NULL OR (l.position, -l.id) > (
               SELECT position, -id FROM vnode_locations WHERE id = $1 AND is_public
           ))
         ORDER BY l.position, l.id DESC LIMIT $2",
    )
    .bind(before)
    .bind(limit)
    .bind(country)
    .bind(city)
    .fetch_all(pool)
    .await
}

pub async fn list(
    pool: &sqlx::PgPool,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Location>, sqlx::Error> {
    sqlx::query_as(
        "SELECT l.*, l.accepts_deployments AND EXISTS (
             SELECT 1 FROM vnodes n WHERE n.location_id = l.id
                 AND n.accepts_deployments AND NOT n.maintenance_mode
         ) AS has_eligible_nodes
         FROM vnode_locations l
         WHERE $1::bigint IS NULL OR (l.position, -l.id) > (
             SELECT position, -id FROM vnode_locations WHERE id = $1
         )
         ORDER BY position, id DESC LIMIT $2",
    )
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn get<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
) -> Result<Option<Location>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM vnode_locations WHERE id = $1")
        .bind(id)
        .fetch_optional(executor)
        .await
}

pub async fn lock(
    transaction: &mut crate::db::Transaction<'_>,
    id: i64,
) -> Result<Option<Location>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM vnode_locations WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **transaction)
        .await
}

pub async fn timezone_exists(pool: &sqlx::PgPool, name: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1)")
        .bind(name)
        .fetch_one(pool)
        .await
}

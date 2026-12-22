use crate::db::Transaction;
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

pub struct LocationFields {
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
}

pub async fn list_public_locations(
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

pub async fn list_vnode_locations(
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

pub async fn get_vnode_location<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
) -> Result<Option<Location>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM vnode_locations WHERE id = $1")
        .bind(id)
        .fetch_optional(executor)
        .await
}

pub async fn lock_vnode_location(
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

pub async fn create_vnode_location(
    transaction: &mut Transaction<'_>,
    id: i64,
    actor_id: Option<i64>,
    input: LocationFields,
) -> Result<Location, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO vnode_locations (id, label, description, color_hex, slug, created_by,
             country_code, city, region, latitude, longitude, timezone, provider, datacenter,
             is_public, accepts_deployments, position)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
         RETURNING *",
    )
    .bind(id)
    .bind(input.label)
    .bind(input.description)
    .bind(input.color_hex)
    .bind(input.slug)
    .bind(actor_id)
    .bind(input.country_code)
    .bind(input.city)
    .bind(input.region)
    .bind(input.latitude)
    .bind(input.longitude)
    .bind(input.timezone)
    .bind(input.provider)
    .bind(input.datacenter)
    .bind(input.is_public)
    .bind(input.accepts_deployments)
    .bind(input.position)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn update_vnode_location(
    transaction: &mut Transaction<'_>,
    id: i64,
    input: LocationFields,
) -> Result<Location, sqlx::Error> {
    sqlx::query_as(
        "UPDATE vnode_locations SET label = $2, description = $3, color_hex = $4, slug = $5,
             country_code = $6, city = $7, region = $8, latitude = $9, longitude = $10,
             timezone = $11, provider = $12, datacenter = $13, is_public = $14,
             accepts_deployments = $15, position = $16, updated_at = NOW()
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(input.label)
    .bind(input.description)
    .bind(input.color_hex)
    .bind(input.slug)
    .bind(input.country_code)
    .bind(input.city)
    .bind(input.region)
    .bind(input.latitude)
    .bind(input.longitude)
    .bind(input.timezone)
    .bind(input.provider)
    .bind(input.datacenter)
    .bind(input.is_public)
    .bind(input.accepts_deployments)
    .bind(input.position)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn delete_vnode_location(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vnode_locations WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn vnode_location_exists(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<bool, sqlx::Error> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT id FROM vnode_locations WHERE id = $1 FOR KEY SHARE")
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await?;

    Ok(found.is_some())
}

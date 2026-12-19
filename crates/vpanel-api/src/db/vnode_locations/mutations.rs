use super::Location;
use crate::db::Transaction;

pub struct Input {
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

pub async fn create(
    transaction: &mut Transaction<'_>,
    id: i64,
    actor_id: Option<i64>,
    input: Input,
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

pub async fn update(
    transaction: &mut Transaction<'_>,
    id: i64,
    input: Input,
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

pub async fn delete(transaction: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vnode_locations WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn exists(transaction: &mut Transaction<'_>, id: i64) -> Result<bool, sqlx::Error> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT id FROM vnode_locations WHERE id = $1 FOR KEY SHARE")
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await?;

    Ok(found.is_some())
}

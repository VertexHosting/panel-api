pub mod aliases;
pub mod credentials;
pub mod placement;

use crate::db::Transaction;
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

pub struct VNodeMetadata<'a> {
    pub location_id: i64,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub load_offset: i16,
    pub accepts_deployments: bool,
}

pub struct NewVNode<'a> {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub metadata: VNodeMetadata<'a>,
    pub endpoint: &'a str,
    pub encrypted_token: &'a [u8],
    pub maintenance_mode: bool,
}

pub async fn list_vnodes(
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

pub async fn get_vnode<'e>(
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

pub async fn lock_vnode(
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

pub async fn create_vnode(
    transaction: &mut Transaction<'_>,
    input: NewVNode<'_>,
) -> Result<VNode, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO vnodes (id, location_id, label, description, endpoint, api_token_encrypted, maintenance_mode, created_by, load_offset, accepts_deployments)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id,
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
            updated_at",
    )
    .bind(input.id)
    .bind(input.metadata.location_id)
    .bind(input.metadata.label)
    .bind(input.metadata.description)
    .bind(input.endpoint)
    .bind(input.encrypted_token)
    .bind(input.maintenance_mode)
    .bind(input.actor_id)
    .bind(input.metadata.load_offset)
    .bind(input.metadata.accepts_deployments)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn update_vnode(
    transaction: &mut Transaction<'_>,
    id: i64,
    input: VNodeMetadata<'_>,
) -> Result<VNode, sqlx::Error> {
    sqlx::query_as(
        "UPDATE vnodes SET location_id = $2, label = $3, description = $4, load_offset = $5, accepts_deployments = $6, updated_at = NOW()
         WHERE id = $1 RETURNING id,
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
            updated_at",
    )
    .bind(id)
    .bind(input.location_id)
    .bind(input.label)
    .bind(input.description)
    .bind(input.load_offset)
    .bind(input.accepts_deployments)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn update_vnode_credentials(
    transaction: &mut Transaction<'_>,
    id: i64,
    encrypted: &[u8],
) -> Result<VNode, sqlx::Error> {
    sqlx::query_as(
        "UPDATE vnodes SET api_token_encrypted = $2, updated_at = NOW() WHERE id = $1 RETURNING id,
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
            updated_at",
    )
    .bind(id)
    .bind(encrypted)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn change_vnode_endpoint(
    transaction: &mut Transaction<'_>,
    id: i64,
    endpoint: &str,
    encrypted: &[u8],
) -> Result<VNode, sqlx::Error> {
    sqlx::query_as("UPDATE vnodes SET endpoint = $2, api_token_encrypted = $3, updated_at = NOW() WHERE id = $1 RETURNING id,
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
            updated_at")
        .bind(id).bind(endpoint).bind(encrypted).fetch_one(&mut **transaction).await
}

pub async fn set_vnode_maintenance(
    transaction: &mut Transaction<'_>,
    id: i64,
    enabled: bool,
) -> Result<VNode, sqlx::Error> {
    sqlx::query_as(
        "UPDATE vnodes SET maintenance_mode = $2, updated_at = NOW() WHERE id = $1 RETURNING id,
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
            updated_at",
    )
    .bind(id)
    .bind(enabled)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn delete_vnode(transaction: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vnodes WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

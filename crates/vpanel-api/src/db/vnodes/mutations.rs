use super::VNode;
use crate::db::Transaction;

pub struct Input<'a> {
    pub location_id: i64,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub load_offset: i16,
    pub accepts_deployments: bool,
}

pub struct NewVNode<'a> {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub metadata: Input<'a>,
    pub endpoint: &'a str,
    pub encrypted_token: &'a [u8],
    pub maintenance_mode: bool,
}

pub async fn create(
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

pub async fn update(
    transaction: &mut Transaction<'_>,
    id: i64,
    input: Input<'_>,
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

pub async fn credentials(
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

pub async fn endpoint(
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

pub async fn maintenance(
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

pub async fn delete(transaction: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vnodes WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

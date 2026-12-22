use crate::db::Transaction;
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Credentials {
    pub id: i64,
    pub endpoint: String,
    pub api_token_encrypted: Vec<u8>,
}

#[derive(sqlx::FromRow)]
pub struct MonitoringTarget {
    #[sqlx(flatten)]
    pub credentials: Credentials,
    pub load_offset: i16,
    pub placement_paused: bool,
}

pub async fn monitoring_target(
    pool: &PgPool,
    id: i64,
) -> Result<Option<MonitoringTarget>, sqlx::Error> {
    sqlx::query_as(
        "SELECT n.id, n.endpoint, n.api_token_encrypted, n.load_offset,
                (n.maintenance_mode OR NOT n.accepts_deployments OR NOT l.accepts_deployments)
                    AS placement_paused
         FROM vnodes n JOIN vnode_locations l ON l.id = n.location_id WHERE n.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn get_vnode_credentials(
    pool: &PgPool,
    id: i64,
) -> Result<Option<Credentials>, sqlx::Error> {
    sqlx::query_as("SELECT id, endpoint, api_token_encrypted FROM vnodes WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn lock_vnode_credentials(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Credentials>, sqlx::Error> {
    sqlx::query_as("SELECT id, endpoint, api_token_encrypted FROM vnodes WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **transaction)
        .await
}

pub async fn list_vnode_ids(pool: &PgPool, after: Option<i64>) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM vnodes WHERE $1::bigint IS NULL OR id > $1 ORDER BY id LIMIT 100",
    )
    .bind(after)
    .fetch_all(pool)
    .await
}

pub async fn list_vnode_credentials(
    pool: &PgPool,
    after: Option<i64>,
) -> Result<Vec<Credentials>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, endpoint, api_token_encrypted FROM vnodes
         WHERE $1::bigint IS NULL OR id > $1 ORDER BY id LIMIT 100",
    )
    .bind(after)
    .fetch_all(pool)
    .await
}

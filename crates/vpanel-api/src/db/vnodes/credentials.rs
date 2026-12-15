use crate::db::Transaction;
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Credentials {
    pub id: i64,
    pub endpoint: String,
    pub api_token_encrypted: Vec<u8>,
}

pub async fn get(pool: &PgPool, id: i64) -> Result<Option<Credentials>, sqlx::Error> {
    sqlx::query_as("SELECT id, endpoint, api_token_encrypted FROM vnodes WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn lock(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Credentials>, sqlx::Error> {
    sqlx::query_as("SELECT id, endpoint, api_token_encrypted FROM vnodes WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **transaction)
        .await
}

pub async fn ids(pool: &PgPool, after: Option<i64>) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM vnodes WHERE $1::bigint IS NULL OR id > $1 ORDER BY id LIMIT 100",
    )
    .bind(after)
    .fetch_all(pool)
    .await
}

pub async fn batch(pool: &PgPool, after: Option<i64>) -> Result<Vec<Credentials>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, endpoint, api_token_encrypted FROM vnodes
         WHERE $1::bigint IS NULL OR id > $1 ORDER BY id LIMIT 100",
    )
    .bind(after)
    .fetch_all(pool)
    .await
}

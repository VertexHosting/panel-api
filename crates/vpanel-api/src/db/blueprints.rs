use super::Transaction;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;
use vertex_blueprint::Blueprint;

#[derive(sqlx::FromRow, Serialize)]
pub struct BlueprintSummary {
    pub id: String,
    pub identifier: String,
    pub version: String,
    pub name: String,
    pub filename: String,
    pub size_bytes: i32,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
pub struct BlueprintFile {
    pub sha256: String,
    pub filename: String,
    pub package: Vec<u8>,
}

// Keep the archive out of directory queries, including searches and pagination.
pub async fn list_blueprints(
    pool: &PgPool,
    before: Option<i64>,
    limit: i64,
    search: &str,
) -> Result<Vec<BlueprintSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id::text, identifier, version, name, filename, size_bytes, sha256, created_at
         FROM blueprints
         WHERE ($1::bigint IS NULL OR blueprints.id < $1)
           AND ($3 = '' OR strpos(lower(name), lower($3)) > 0
             OR strpos(lower(identifier), lower($3)) > 0
             OR strpos(lower(version), lower($3)) > 0
             OR strpos(lower(filename), lower($3)) > 0
             OR starts_with(sha256, lower($3)))
         ORDER BY blueprints.id DESC LIMIT $2",
    )
    .bind(before)
    .bind(limit)
    .bind(search)
    .fetch_all(pool)
    .await
}

pub async fn get_blueprint_file(
    pool: &PgPool,
    id: i64,
) -> Result<Option<BlueprintFile>, sqlx::Error> {
    sqlx::query_as("SELECT filename, sha256, package FROM blueprints WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn insert_blueprint(
    tx: &mut Transaction<'_>,
    id: i64,
    uploaded_by: Option<i64>,
    info: &Blueprint,
    filename: &str,
    package: &[u8],
) -> Result<BlueprintSummary, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO blueprints (id, uploaded_by, identifier, version, name, filename, package)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id::text, identifier, version, name, filename, size_bytes, sha256, created_at",
    )
    .bind(id)
    .bind(uploaded_by)
    .bind(&info.identifier)
    .bind(&info.version)
    .bind(&info.name)
    .bind(filename)
    .bind(package)
    .fetch_one(&mut **tx)
    .await
}

pub async fn replace_blueprint(
    tx: &mut Transaction<'_>,
    id: i64,
    expected_sha256: &str,
    info: &Blueprint,
    filename: &str,
    package: &[u8],
) -> Result<Option<BlueprintSummary>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE blueprints
         SET identifier = $3, version = $4, name = $5, filename = $6, package = $7
         WHERE id = $1 AND sha256 = $2
         RETURNING id::text, identifier, version, name, filename, size_bytes, sha256, created_at",
    )
    .bind(id)
    .bind(expected_sha256)
    .bind(&info.identifier)
    .bind(&info.version)
    .bind(&info.name)
    .bind(filename)
    .bind(package)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn delete_blueprint(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<BlueprintSummary>, sqlx::Error> {
    sqlx::query_as(
        "DELETE FROM blueprints WHERE id = $1
         RETURNING id::text, identifier, version, name, filename, size_bytes, sha256, created_at",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
}

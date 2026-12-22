pub mod members;

use super::Transaction;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{Executor, PgPool, Postgres};

#[derive(sqlx::FromRow)]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub owner_id: i64,
    pub owner: String,
    pub owner_name: String,
    pub created_at: DateTime<Utc>,
    pub permissions: Option<String>,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Destination {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub owner_name: String,
}

pub async fn list_workspaces<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    user: i64,
    id: Option<i64>,
) -> Result<Vec<Workspace>, sqlx::Error> {
    sqlx::query_as(
        "SELECT w.id, w.name, w.owner_id, u.username AS owner, u.name AS owner_name,
                w.created_at, m.permissions::text
         FROM workspaces w
         JOIN users u ON u.id = w.owner_id
         LEFT JOIN workspace_members m ON m.workspace_id = w.id AND m.user_id = $1 AND m.accepted_at IS NOT NULL
         WHERE (w.owner_id = $1 OR m.id IS NOT NULL) AND ($2::bigint IS NULL OR w.id = $2)
         ORDER BY lower(w.name), w.id",
    )
    .bind(user)
    .bind(id)
    .fetch_all(executor)
    .await
}

pub async fn search_workspaces(
    pool: &PgPool,
    query: &str,
) -> Result<Vec<Destination>, sqlx::Error> {
    sqlx::query_as(
        "SELECT w.id::text, w.name, u.username AS owner, u.name AS owner_name
         FROM workspaces w JOIN users u ON u.id = w.owner_id
         WHERE u.deleted_at IS NULL AND u.acc_disabled_at IS NULL
           AND (w.id::text = $1 OR strpos(lower(w.name), lower($1)) > 0
               OR strpos(lower(u.username), lower($1)) > 0 OR strpos(lower(u.name), lower($1)) > 0)
         ORDER BY CASE
             WHEN w.id::text = $1 THEN 0
             WHEN lower($1) IN (lower(w.name), lower(u.username), lower(u.name)) THEN 1
             WHEN starts_with(lower(w.name), lower($1)) OR starts_with(lower(u.username), lower($1))
                 OR starts_with(lower(u.name), lower($1)) THEN 2
             ELSE 3
         END, lower(w.name), w.id LIMIT 15",
    )
    .bind(query)
    .fetch_all(pool)
    .await
}

pub async fn create_workspace(
    tx: &mut Transaction<'_>,
    id: i64,
    owner: i64,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO workspaces (id, owner_id, name) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(owner)
        .bind(name)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn rename_workspace(
    tx: &mut Transaction<'_>,
    id: i64,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE workspaces SET name = $2 WHERE id = $1")
        .bind(id)
        .bind(name)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn delete_workspace(tx: &mut Transaction<'_>, id: i64) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM workspaces WHERE id = $1 AND NOT EXISTS
         (SELECT FROM workspace_instances WHERE workspace_id = $1)",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn owns_workspaces(tx: &mut Transaction<'_>, user: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT FROM workspaces WHERE owner_id = $1)")
        .bind(user)
        .fetch_one(&mut **tx)
        .await
}

pub async fn clear_workspace_user(tx: &mut Transaction<'_>, user: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM workspace_members
         WHERE user_id = $1 OR (invited_by = $1 AND accepted_at IS NULL)",
    )
    .bind(user)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE instances SET owner_id = NULL WHERE owner_id = $1")
        .bind(user)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

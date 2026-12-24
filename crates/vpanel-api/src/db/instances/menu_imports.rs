use super::Instance;
use crate::db::Transaction;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{Executor, PgPool, Postgres};

#[derive(Serialize)]
pub struct MenuImportPreview {
    pub revision: String,
    pub existing: i64,
    pub has_scripts: bool,
}

pub struct PendingMenuImport<'a> {
    pub instance_id: i64,
    pub attempt: &'a str,
    pub actor_id: Option<i64>,
    pub session_id: Option<i64>,
    pub panel_api_key_id: Option<i64>,
    pub admin: bool,
    pub revision: &'a str,
    pub menus: Value,
}

#[derive(sqlx::FromRow)]
pub struct MenuImportJob {
    pub instance_id: i64,
    pub attempt: String,
    pub actor_id: Option<i64>,
    pub session_id: Option<i64>,
    pub panel_api_key_id: Option<i64>,
    pub admin: bool,
    pub vnode_id: i64,
    pub remote_id: String,
    pub expired: bool,
    pub named_applications: bool,
}

// Check both menu and item edits without loading script bodies. Include the
// assignment so a transfer during installation invalidates the confirmation.
pub async fn preview_menu_import<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    row: &Instance,
    instance: bool,
    application_ids: &[String],
) -> Result<MenuImportPreview, sqlx::Error> {
    let (existing, has_scripts, versions): (i64, bool, String) = sqlx::query_as(
        r#"
        SELECT count(DISTINCT m.id), coalesce(bool_or(i.script IS NOT NULL), false),
               coalesce(string_agg(concat_ws(':', m.id, extract(epoch FROM m.updated_at),
                        i.id, extract(epoch FROM i.updated_at)), ',' ORDER BY m.id, i.id), '')
        FROM instance_menus m
        LEFT JOIN instance_menu_items i ON i.menu_id = m.id
        WHERE m.instance_id = $1 AND (
            ($2 AND m.application_id IS NULL) OR m.application_id = ANY($3::text[])
        )
        "#,
    )
    .bind(row.id)
    .bind(instance)
    .bind(application_ids)
    .fetch_one(executor)
    .await?;

    // Keep pending confirmations from single-app clients valid across an upgrade.
    let application = match application_ids {
        [] => "false".to_owned(),
        [id] if id == &row.remote_id => "true".to_owned(),
        ids => ids.join(","),
    };
    let key = format!(
        "{}:{}:{}:{:?}:{:?}:{instance}:{application}:{versions}",
        row.id, row.vnode_id, row.remote_id, row.owner_id, row.workspace_id
    );

    Ok(MenuImportPreview {
        revision: hex::encode(Sha256::digest(key)),
        existing,
        has_scripts,
    })
}

pub async fn clear_menu_import(
    tx: &mut Transaction<'_>,
    row: &Instance,
    instance: bool,
    application_ids: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM instance_menus WHERE instance_id = $1 AND (
            ($2 AND application_id IS NULL) OR application_id = ANY($3::text[])
        )",
    )
    .bind(row.id)
    .bind(instance)
    .bind(application_ids)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn enqueue_menu_import(
    pool: &PgPool,
    input: PendingMenuImport<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO instance_menu_imports
            (instance_id, attempt, actor_id, session_id, admin, revision, menus, panel_api_key_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (instance_id) DO UPDATE SET
            attempt = excluded.attempt, actor_id = excluded.actor_id,
            session_id = excluded.session_id, panel_api_key_id = excluded.panel_api_key_id, admin = excluded.admin,
            revision = excluded.revision, menus = excluded.menus,
            state = 'pending', check_after = NOW(), created_at = NOW()
        "#,
    )
    .bind(input.instance_id)
    .bind(input.attempt)
    .bind(input.actor_id)
    .bind(input.session_id)
    .bind(input.admin)
    .bind(input.revision)
    .bind(input.menus)
    .bind(input.panel_api_key_id)
    .execute(pool)
    .await?;
    Ok(())
}

// Reserve a short polling interval across replicas. Never hold a transaction
// while waiting for vNode. A crashed worker's jobs become eligible again.
pub async fn due_menu_imports(pool: &PgPool) -> Result<Vec<MenuImportJob>, sqlx::Error> {
    sqlx::query_as(
        r#"
        WITH due AS (
            SELECT instance_id FROM instance_menu_imports
            WHERE state = 'pending' AND check_after <= NOW()
            ORDER BY check_after LIMIT 8 FOR UPDATE SKIP LOCKED
        )
        UPDATE instance_menu_imports m SET check_after = NOW() + INTERVAL '8 seconds'
        FROM due, instances i
        WHERE m.instance_id = due.instance_id AND i.id = m.instance_id
        RETURNING m.instance_id, m.attempt, m.actor_id, m.session_id, m.panel_api_key_id, m.admin,
                  i.vnode_id, i.remote_id, m.created_at < NOW() - INTERVAL '24 hours' AS expired,
                  jsonb_path_exists(m.menus, '$[*].application') AS named_applications
        "#,
    )
    .fetch_all(pool)
    .await
}

pub async fn lock_menu_import(
    tx: &mut Transaction<'_>,
    job: &MenuImportJob,
) -> Result<Option<(String, Value)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT revision, menus FROM instance_menu_imports
         WHERE instance_id = $1 AND attempt = $2 AND state = 'pending' FOR UPDATE",
    )
    .bind(job.instance_id)
    .bind(&job.attempt)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn finish_menu_import<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    job: &MenuImportJob,
    state: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE instance_menu_imports SET state = $3, menus = NULL
         WHERE instance_id = $1 AND attempt = $2 AND state = 'pending'",
    )
    .bind(job.instance_id)
    .bind(&job.attempt)
    .bind(state)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn clear_skipped(tx: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM instance_menu_imports WHERE instance_id = $1 AND state = 'skipped'")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn get_menu_import_status(
    pool: &PgPool,
    id: i64,
    attempt: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT state FROM instance_menu_imports WHERE instance_id = $1 AND attempt = $2",
    )
    .bind(id)
    .bind(attempt)
    .fetch_optional(pool)
    .await
}

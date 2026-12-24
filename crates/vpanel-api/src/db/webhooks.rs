pub mod delivery;
pub mod resources;
pub mod subscription;

use crate::db::Transaction;
use chrono::{DateTime, Utc};

#[derive(sqlx::FromRow)]
pub struct Webhook {
    pub id: i64,

    pub name: String,
    pub description: Option<String>,
    pub enabled: bool,

    pub url: String,
    #[sqlx(default)]
    pub signing_secret_encrypted: Vec<u8>,

    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by: Option<i64>,
}

pub struct NewWebhook<'a> {
    pub id: i64,

    pub name: &'a str,
    pub description: Option<&'a str>,
    pub enabled: bool,

    pub url: &'a str,
    pub signing_secret_encrypted: &'a [u8],

    pub created_by: Option<i64>,
}

pub struct UpdateWebhook<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub enabled: bool,

    pub url: &'a str,
}

pub async fn create_webhook(
    tx: &mut Transaction<'_>,
    webhook: NewWebhook<'_>,
) -> Result<Webhook, sqlx::Error> {
    sqlx::query_as(
        r#"
        INSERT INTO webhooks (id, name, description, enabled, url,
                              signing_secret_encrypted, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING *
        "#,
    )
    .bind(webhook.id)
    .bind(webhook.name)
    .bind(webhook.description)
    .bind(webhook.enabled)
    .bind(webhook.url)
    .bind(webhook.signing_secret_encrypted)
    .bind(webhook.created_by)
    .fetch_one(&mut **tx)
    .await
}

pub async fn list_webhooks(
    tx: &mut Transaction<'_>,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Webhook>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT
            w.id, w.name, w.description, w.enabled,
            w.url, w.created_at, w.updated_at, w.created_by
        FROM webhooks w
        WHERE ($1::bigint IS NULL OR w.id < $1)
        ORDER BY w.id DESC
        LIMIT $2
        "#,
    )
    .bind(before)
    .bind(limit)
    .fetch_all(&mut **tx)
    .await
}

pub async fn get_webhook(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Webhook>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT
            w.id, w.name, w.description, w.enabled,
            w.url, w.created_at, w.updated_at, w.created_by
        FROM webhooks w
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn lock_webhook(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Webhook>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM webhooks WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

pub async fn set_webhook_secret(
    tx: &mut Transaction<'_>,
    id: i64,
    encrypted: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE webhooks SET signing_secret_encrypted = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind(id)
    .bind(encrypted)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn update_webhook(
    tx: &mut Transaction<'_>,
    id: i64,
    input: UpdateWebhook<'_>,
) -> Result<Webhook, sqlx::Error> {
    sqlx::query_as(
        r#"
        UPDATE webhooks
        SET name = $1, description = $2, enabled = $3, url = $4,
            updated_at = NOW()
        WHERE id = $5
        RETURNING id, name, description, enabled, url, created_at, updated_at, created_by
        "#,
    )
    .bind(input.name)
    .bind(input.description)
    .bind(input.enabled)
    .bind(input.url)
    .bind(id)
    .fetch_one(&mut **tx)
    .await
}

pub async fn delete_webhook(tx: &mut Transaction<'_>, id: i64) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query(
        r#"
        DELETE FROM webhooks WHERE id = $1
        "#,
    )
    .bind(id)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        != 0)
}

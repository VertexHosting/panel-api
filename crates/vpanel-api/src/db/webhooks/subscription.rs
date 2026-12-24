use crate::db::Transaction;
use crate::webhooks::events::Event;
use chrono::{DateTime, Utc};
use serde_json::Value;

#[derive(sqlx::FromRow)]
pub struct Subscription {
    pub id: i64,
    pub webhook_id: i64,

    pub event: Event,
    pub filters: Value,

    pub created_at: DateTime<Utc>,
}

pub struct NewSubscription<'a> {
    pub id: i64,
    pub webhook_id: i64,

    pub event: &'a Event,
    pub filters: Value,
}

pub struct UpdateSubscription<'a> {
    pub event: &'a Event,
    pub filters: Value,
}

pub async fn create_subscription(
    tx: &mut Transaction<'_>,
    subscription: NewSubscription<'_>,
) -> Result<Subscription, sqlx::Error> {
    sqlx::query_as(
        r#"
        INSERT INTO webhook_subscriptions (id, webhook_id, event, filters)
        VALUES ($1, $2, $3, $4)
        RETURNING *
        "#,
    )
    .bind(subscription.id)
    .bind(subscription.webhook_id)
    .bind(subscription.event)
    .bind(subscription.filters)
    .fetch_one(&mut **tx)
    .await
}

pub async fn list_subscriptions(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Subscription>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, webhook_id, event, filters, created_at
        FROM webhook_subscriptions
        WHERE webhook_id = $1 AND ($2::bigint IS NULL OR id < $2)
        ORDER BY id DESC LIMIT $3
        "#,
    )
    .bind(webhook_id)
    .bind(before)
    .bind(limit)
    .fetch_all(&mut **tx)
    .await
}

pub async fn get_subscription(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
    subscription_id: i64,
) -> Result<Option<Subscription>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, webhook_id, event, filters, created_at
        FROM webhook_subscriptions
        WHERE id = $1 AND webhook_id = $2
        "#,
    )
    .bind(subscription_id)
    .bind(webhook_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn update_subscription(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
    subscription_id: i64,
    input: UpdateSubscription<'_>,
) -> Result<Subscription, sqlx::Error> {
    sqlx::query_as(
        r#"
        UPDATE webhook_subscriptions
        SET event = $1, filters = $2
        WHERE id = $3 AND webhook_id = $4
        RETURNING id, webhook_id, event, filters, created_at
        "#,
    )
    .bind(input.event)
    .bind(input.filters)
    .bind(subscription_id)
    .bind(webhook_id)
    .fetch_one(&mut **tx)
    .await
}

pub async fn delete_subscription(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
    subscription_id: i64,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query(
        r#"
        DELETE FROM webhook_subscriptions WHERE id = $1 AND webhook_id = $2
        "#,
    )
    .bind(subscription_id)
    .bind(webhook_id)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        != 0)
}

pub async fn find_matching_subscriptions(
    tx: &mut Transaction<'_>,
    event: &Event,
    context: &Value,
) -> Result<Vec<Subscription>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT s.*
        FROM webhook_subscriptions s
        JOIN webhooks w ON w.id = s.webhook_id
        WHERE w.enabled = true
            AND s.event = $1
            AND $2::jsonb @> s.filters
        ORDER BY w.id, s.id
        FOR SHARE OF w, s
        "#,
    )
    .bind(event)
    .bind(context)
    .fetch_all(&mut **tx)
    .await
}

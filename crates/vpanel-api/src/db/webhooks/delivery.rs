use crate::db::Transaction;
use crate::webhooks::events::Event;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::time::Duration;

pub const DELIVERY_CHANNEL: &str = "webhook_deliveries";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum DeliveryState {
    Pending,
    Delivered,
    Failed,
}

#[derive(sqlx::FromRow)]
pub struct Delivery {
    pub id: i64,
    pub event_id: i64,
    pub subscription_id: i64,

    pub event: Event,
    pub filters: Value,
    pub payload: Value,

    pub state: DeliveryState,
    pub attempts: i32,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub last_http_status: Option<i16>,
    pub last_error: Option<String>,

    pub next_attempt_at: Option<DateTime<Utc>>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub struct NewDelivery<'a> {
    pub id: i64,
    pub event_id: i64,
    pub subscription_id: i64,

    pub event: &'a Event,
    pub filters: &'a Value,
    pub payload: &'a Value,
}

// Only the worker needs the destination and signing secret.
#[derive(sqlx::FromRow)]
pub struct ClaimedDelivery {
    #[sqlx(flatten)]
    pub delivery: Delivery,
    pub webhook_id: i64,
    pub url: String,
    pub signing_secret_encrypted: Vec<u8>,
}

pub enum DeliveryOutcome<'a> {
    Delivered {
        http_status: i16,
    },
    Retry {
        http_status: Option<i16>,
        error: &'a str,
        delay: Duration,
    },
    Failed {
        http_status: Option<i16>,
        error: &'a str,
    },
}

impl ClaimedDelivery {
    /// Returns false if the delivery was deleted, completed or claimed by another worker.
    pub async fn finish(
        self,
        pool: &PgPool,
        outcome: DeliveryOutcome<'_>,
    ) -> Result<bool, sqlx::Error> {
        let (state, status, error, retry_seconds) = match outcome {
            DeliveryOutcome::Delivered { http_status } => {
                (DeliveryState::Delivered, Some(http_status), None, None)
            }
            DeliveryOutcome::Retry {
                http_status,
                error,
                delay,
            } => (
                DeliveryState::Pending,
                http_status,
                Some(error),
                Some(delay.as_secs_f64()),
            ),
            DeliveryOutcome::Failed { http_status, error } => {
                (DeliveryState::Failed, http_status, Some(error), None)
            }
        };

        // A slow worker must never overwrite the result of a newer attempt.
        let result = sqlx::query(
            r#"
            UPDATE webhook_deliveries
            SET state = $3,
                last_http_status = $4,
                last_error = $5,
                next_attempt_at = CASE WHEN $3 = 'pending' THEN NOW() + make_interval(secs => $6) END,
                delivered_at = CASE WHEN $3 = 'delivered' THEN NOW() END
            WHERE id = $1 AND attempts = $2 AND state = 'pending'
            "#,
        )
        .bind(self.delivery.id)
        .bind(self.delivery.attempts)
        .bind(state)
        .bind(status)
        .bind(error)
        .bind(retry_seconds)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() != 0)
    }
}

/// Returns false if this subscription already has a delivery for the event.
pub async fn enqueue_delivery(
    tx: &mut Transaction<'_>,
    delivery: NewDelivery<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        INSERT INTO webhook_deliveries (id, event_id, subscription_id, event, filters, payload)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (event_id, subscription_id) DO NOTHING
        "#,
    )
    .bind(delivery.id)
    .bind(delivery.event_id)
    .bind(delivery.subscription_id)
    .bind(delivery.event)
    .bind(delivery.filters)
    .bind(delivery.payload)
    .execute(&mut **tx)
    .await?;

    if result.rows_affected() == 0 {
        return Ok(false);
    }

    // PostgreSQL wakes listeners only after the caller commits the event.
    sqlx::query("SELECT pg_notify($1, '')")
        .bind(DELIVERY_CHANNEL)
        .execute(&mut **tx)
        .await?;

    Ok(true)
}

pub async fn list_deliveries(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Delivery>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT d.* FROM webhook_deliveries d
        JOIN webhook_subscriptions s ON s.id = d.subscription_id
        WHERE s.webhook_id = $1 AND ($2::bigint IS NULL OR d.id < $2)
        ORDER BY d.id DESC
        LIMIT $3
        "#,
    )
    .bind(webhook_id)
    .bind(before)
    .bind(limit)
    .fetch_all(&mut **tx)
    .await
}

pub async fn get_delivery(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
    delivery_id: i64,
) -> Result<Option<Delivery>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT d.* FROM webhook_deliveries d
        JOIN webhook_subscriptions s ON s.id = d.subscription_id
        WHERE s.webhook_id = $1 AND d.id = $2
        "#,
    )
    .bind(webhook_id)
    .bind(delivery_id)
    .fetch_optional(&mut **tx)
    .await
}

/// Never forward queued data to a different destination after a URL edit.
pub async fn cancel_pending_deliveries(
    tx: &mut Transaction<'_>,
    webhook_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE webhook_deliveries d
        SET state = 'failed', next_attempt_at = NULL, last_error = 'Webhook destination changed'
        FROM webhook_subscriptions s
        WHERE d.subscription_id = s.id AND s.webhook_id = $1 AND d.state = 'pending'
        "#,
    )
    .bind(webhook_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Reserve one due delivery. The HTTP request must finish within the 30-second lease.
pub async fn claim_delivery(pool: &PgPool) -> Result<Option<ClaimedDelivery>, sqlx::Error> {
    // Lock just the delivery row. The statement commits before the worker sends anything.
    sqlx::query_as(
        r#"
        WITH due AS (
            SELECT d.id, w.id AS webhook_id, w.url, w.signing_secret_encrypted
            FROM webhook_deliveries d
            JOIN webhook_subscriptions s ON s.id = d.subscription_id
            JOIN webhooks w ON w.id = s.webhook_id
            WHERE d.state = 'pending' AND d.next_attempt_at <= NOW() AND w.enabled
            ORDER BY d.next_attempt_at, d.id
            LIMIT 1
            FOR UPDATE OF d SKIP LOCKED
        )
        UPDATE webhook_deliveries d
        SET attempts = d.attempts + 1,
            last_attempt_at = NOW(),
            next_attempt_at = NOW() + INTERVAL '30 seconds'
        FROM due
        WHERE d.id = due.id
        RETURNING d.*, due.webhook_id, due.url, due.signing_secret_encrypted
        "#,
    )
    .fetch_optional(pool)
    .await
}

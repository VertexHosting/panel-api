use crate::{
    extractors::{
        json::Json,
        pagination::Pagination,
        path::{NestedSnowflakePath, SnowflakePath},
        permissions::Require,
    },
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::webhooks::{
        CreateSubscriptionInput, CreateWebhookInput, Delivery, Subscription,
        UpdateSubscriptionInput, UpdateWebhookInput, Webhook,
    },
    state::AppState,
    webhooks::{
        events::{Event, EventFilter},
        sender::WebhookSender,
    },
};
use axum::extract::{Path, State};
use serde_json::{Value, json};
use url::Url;

type ViewWebhooks = Require<{ Permission::WebhooksView as u16 }>;
type ManageWebhooks = Require<{ Permission::WebhooksManage as u16 }>;
type RotateSecrets = Require<{ Permission::WebhooksSecrets as u16 }>;

pub async fn list_webhook_events(_access: ViewWebhooks) -> ApiResponse<Value> {
    let mut events = Vec::new();
    for event in Event::ALL {
        events.push(json!({
            "event": event.as_str(),
            "allowed_filters": event.allowed_filters(),
            "example": WebhookSender::example(event),
        }));
    }
    ApiResponse::ok(json!({"events": events}))
}

pub async fn list_resources(
    State(state): State<AppState>,
    access: ViewWebhooks,
    Path(filter): Path<EventFilter>,
    page: Pagination,
) -> Result<ApiResponse<Value>, ApiError> {
    let mut rows = state
        .services
        .webhooks
        .list_resources(&access.actor, filter, page.before, page.limit + 1)
        .await?;
    let cursor = next_cursor(&mut rows, page.limit, |row| row.id);
    let mut resources = Vec::new();
    for row in rows {
        let mut item = json!({"id": row.id.to_string(), "name": row.name});
        if let Some(id) = row.vnode_id {
            item["vnode_id"] = json!(id.to_string());
        }
        resources.push(item);
    }
    Ok(ApiResponse::ok(
        json!({"resources": resources, "next_cursor": cursor}),
    ))
}

pub async fn list_webhooks(
    State(state): State<AppState>,
    access: ViewWebhooks,
    page: Pagination,
) -> Result<ApiResponse<Value>, ApiError> {
    let mut rows = state
        .services
        .webhooks
        .list_webhooks(page.before, page.limit + 1)
        .await?;
    let cursor = next_cursor(&mut rows, page.limit, |row| row.id);
    let show_url = access.actor.require(Permission::WebhooksManage).is_ok();
    let webhooks: Vec<_> = rows
        .into_iter()
        .map(|row| webhook_response(row, show_url))
        .collect();
    Ok(ApiResponse::ok(
        json!({"webhooks": webhooks, "next_cursor": cursor}),
    ))
}

pub async fn get_webhook(
    State(state): State<AppState>,
    access: ViewWebhooks,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Value>, ApiError> {
    let row = state.services.webhooks.get_webhook(id).await?;
    let show_url = access.actor.require(Permission::WebhooksManage).is_ok();
    Ok(ApiResponse::ok(webhook_response(row, show_url)))
}

pub async fn create_webhook(
    State(state): State<AppState>,
    access: ManageWebhooks,
    Json(input): Json<CreateWebhookInput>,
) -> Result<ApiResponse<Value>, ApiError> {
    let result = state
        .services
        .webhooks
        .create_webhook(&access.actor.principal, input)
        .await?;
    let mut response = webhook_response(result.webhook, true);
    response["signing_secret"] = json!(result.signing_secret.as_str());
    Ok(ApiResponse::created(response))
}

pub async fn update_webhook(
    State(state): State<AppState>,
    access: ManageWebhooks,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<UpdateWebhookInput>,
) -> Result<ApiResponse<Value>, ApiError> {
    let row = state
        .services
        .webhooks
        .update_webhook(&access.actor.principal, id, input)
        .await?;
    Ok(ApiResponse::ok(webhook_response(row, true)))
}

pub async fn rotate_webhook_secret(
    State(state): State<AppState>,
    access: RotateSecrets,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Value>, ApiError> {
    let secret = state
        .services
        .webhooks
        .rotate_webhook_secret(&access.actor.principal, id)
        .await?;
    Ok(ApiResponse::ok(json!({"signing_secret": secret.as_str()})))
}

pub async fn delete_webhook(
    State(state): State<AppState>,
    access: ManageWebhooks,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .webhooks
        .delete_webhook(&access.actor.principal, id)
        .await?;
    Ok(ApiResponse::ok("Webhook deleted"))
}

pub async fn list_subscriptions(
    State(state): State<AppState>,
    access: ViewWebhooks,
    SnowflakePath(webhook_id): SnowflakePath,
    page: Pagination,
) -> Result<ApiResponse<Value>, ApiError> {
    let mut rows = state
        .services
        .webhooks
        .list_subscriptions(webhook_id, page.before, page.limit + 1)
        .await?;
    let cursor = next_cursor(&mut rows, page.limit, |row| row.id);
    let labels = state
        .services
        .webhooks
        .subscription_labels(&access.actor, &rows)
        .await?;
    let subscriptions: Vec<_> = rows.into_iter().map(subscription_response).collect();
    Ok(ApiResponse::ok(
        json!({"subscriptions": subscriptions, "labels": labels, "next_cursor": cursor}),
    ))
}

pub async fn get_subscription(
    State(state): State<AppState>,
    _access: ViewWebhooks,
    NestedSnowflakePath(webhook_id, id): NestedSnowflakePath,
) -> Result<ApiResponse<Value>, ApiError> {
    let row = state
        .services
        .webhooks
        .get_subscription(webhook_id, id)
        .await?;
    Ok(ApiResponse::ok(subscription_response(row)))
}

pub async fn create_subscription(
    State(state): State<AppState>,
    access: ManageWebhooks,
    SnowflakePath(webhook_id): SnowflakePath,
    Json(input): Json<CreateSubscriptionInput>,
) -> Result<ApiResponse<Value>, ApiError> {
    let row = state
        .services
        .webhooks
        .create_subscription(&access.actor.principal, webhook_id, input)
        .await?;
    Ok(ApiResponse::created(subscription_response(row)))
}

pub async fn update_subscription(
    State(state): State<AppState>,
    access: ManageWebhooks,
    NestedSnowflakePath(webhook_id, id): NestedSnowflakePath,
    Json(input): Json<UpdateSubscriptionInput>,
) -> Result<ApiResponse<Value>, ApiError> {
    let row = state
        .services
        .webhooks
        .update_subscription(&access.actor.principal, webhook_id, id, input)
        .await?;
    Ok(ApiResponse::ok(subscription_response(row)))
}

pub async fn delete_subscription(
    State(state): State<AppState>,
    access: ManageWebhooks,
    NestedSnowflakePath(webhook_id, id): NestedSnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .webhooks
        .delete_subscription(&access.actor.principal, webhook_id, id)
        .await?;
    Ok(ApiResponse::ok("Webhook subscription deleted"))
}

pub async fn list_deliveries(
    State(state): State<AppState>,
    _access: ViewWebhooks,
    SnowflakePath(webhook_id): SnowflakePath,
    page: Pagination,
) -> Result<ApiResponse<Value>, ApiError> {
    let mut rows = state
        .services
        .webhooks
        .list_deliveries(webhook_id, page.before, page.limit + 1)
        .await?;
    let cursor = next_cursor(&mut rows, page.limit, |row| row.id);
    let deliveries: Vec<_> = rows.into_iter().map(delivery_response).collect();
    Ok(ApiResponse::ok(
        json!({"deliveries": deliveries, "next_cursor": cursor}),
    ))
}

pub async fn get_delivery(
    State(state): State<AppState>,
    _access: ViewWebhooks,
    NestedSnowflakePath(webhook_id, id): NestedSnowflakePath,
) -> Result<ApiResponse<Value>, ApiError> {
    let row = state.services.webhooks.get_delivery(webhook_id, id).await?;
    Ok(ApiResponse::ok(delivery_response(row)))
}

// The path and query can contain receiver credentials. Only managers see the full URL.
fn webhook_response(row: Webhook, show_url: bool) -> Value {
    let origin = Url::parse(&row.url)
        .ok()
        .map(|url| url.origin().ascii_serialization());
    let mut response = json!({
        "id": row.id.to_string(),
        "name": row.name,
        "description": row.description,
        "enabled": row.enabled,
        "origin": origin,
        "created_by": row.created_by.map(|id| id.to_string()),
        "created_at": row.created_at,
        "updated_at": row.updated_at,
    });
    if show_url {
        response["url"] = Value::String(row.url);
    }
    response
}

fn subscription_response(row: Subscription) -> Value {
    json!({
        "id": row.id.to_string(),
        "webhook_id": row.webhook_id.to_string(),
        "event": row.event,
        "filters": row.filters,
        "created_at": row.created_at,
    })
}

fn delivery_response(row: Delivery) -> Value {
    json!({
        "id": row.id.to_string(),
        "event_id": row.event_id.to_string(),
        "subscription_id": row.subscription_id.to_string(),
        "event": row.event,
        "filters": row.filters,
        "data": row.payload,
        "state": row.state,
        "attempts": row.attempts,
        "last_attempt_at": row.last_attempt_at,
        "last_http_status": row.last_http_status,
        "last_error": row.last_error,
        "next_attempt_at": row.next_attempt_at,
        "delivered_at": row.delivered_at,
        "created_at": row.created_at,
    })
}

fn next_cursor<T>(rows: &mut Vec<T>, limit: i64, id: fn(&T) -> i64) -> Option<String> {
    if rows.len() <= limit as usize {
        return None;
    }
    rows.truncate(limit as usize);
    rows.last().map(|row| id(row).to_string())
}

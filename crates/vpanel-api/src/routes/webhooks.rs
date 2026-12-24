use crate::{handlers::webhooks, state::AppState};
use axum::{
    Router,
    routing::{get, post},
};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/webhooks/resources/{filter}",
            get(webhooks::list_resources),
        )
        .route("/webhooks/events", get(webhooks::list_webhook_events))
        .route(
            "/webhooks",
            get(webhooks::list_webhooks).post(webhooks::create_webhook),
        )
        .route(
            "/webhooks/{id}",
            get(webhooks::get_webhook)
                .patch(webhooks::update_webhook)
                .delete(webhooks::delete_webhook),
        )
        .route(
            "/webhooks/{id}/rotate-secret",
            post(webhooks::rotate_webhook_secret),
        )
        .route(
            "/webhooks/{id}/subscriptions",
            get(webhooks::list_subscriptions).post(webhooks::create_subscription),
        )
        .route(
            "/webhooks/{id}/subscriptions/{subscription_id}",
            get(webhooks::get_subscription)
                .patch(webhooks::update_subscription)
                .delete(webhooks::delete_subscription),
        )
        .route("/webhooks/{id}/deliveries", get(webhooks::list_deliveries))
        .route(
            "/webhooks/{id}/deliveries/{delivery_id}",
            get(webhooks::get_delivery),
        )
}

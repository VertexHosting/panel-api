use super::{Subscription, WebhookService};
use crate::{
    db::webhooks::subscription::{self, NewSubscription, UpdateSubscription},
    permissions::Permission,
    services::{context::ServiceError, sessions::Principal},
    types::{id::Snowflake, patch::Patch},
    webhooks::events::{Event, EventFilter},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateSubscriptionInput {
    event: String,
    #[serde(default)]
    filters: Patch<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateSubscriptionInput {
    event: Option<String>,
    #[serde(default)]
    filters: Patch<Value>,
}

impl WebhookService {
    pub async fn list_subscriptions(
        &self,
        webhook_id: i64,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<Subscription>, ServiceError> {
        let mut tx = self.context.pool().begin().await?;
        Self::require_webhook(&mut tx, webhook_id).await?;
        let rows = subscription::list_subscriptions(&mut tx, webhook_id, before, limit).await?;
        tx.commit().await?;
        Ok(rows)
    }

    pub async fn get_subscription(
        &self,
        webhook_id: i64,
        id: i64,
    ) -> Result<Subscription, ServiceError> {
        let mut tx = self.context.pool().begin().await?;
        let row = subscription::get_subscription(&mut tx, webhook_id, id)
            .await?
            .ok_or(ServiceError::NotFound("Webhook subscription not found"))?;
        tx.commit().await?;
        Ok(row)
    }

    pub async fn create_subscription(
        &self,
        principal: &Principal,
        webhook_id: i64,
        input: CreateSubscriptionInput,
    ) -> Result<Subscription, ServiceError> {
        let event = Self::parse_event(&input.event)?;
        let filters = Self::validate_filters(&event, input.filters.resolve(Some(json!({}))))?;
        let mut tx = self
            .begin_change(principal, Permission::WebhooksManage)
            .await?;
        Self::lock_webhook(&mut tx, webhook_id).await?;
        let id = self.context.next_id()?;
        let row = subscription::create_subscription(
            &mut tx,
            NewSubscription {
                id,
                webhook_id,
                event: &event,
                filters,
            },
        )
        .await?;

        self.commit_change(
            tx,
            principal,
            webhook_id,
            "webhook.subscription_created",
            json!({"subscription_id": id.to_string(), "event": event}),
        )
        .await?;
        Ok(row)
    }

    pub async fn update_subscription(
        &self,
        principal: &Principal,
        webhook_id: i64,
        id: i64,
        input: UpdateSubscriptionInput,
    ) -> Result<Subscription, ServiceError> {
        if input.event.is_none() && !input.filters.changed() {
            return Err(ServiceError::Validation("No subscription changes provided"));
        }
        let mut tx = self
            .begin_change(principal, Permission::WebhooksManage)
            .await?;
        Self::lock_webhook(&mut tx, webhook_id).await?;
        let current = subscription::get_subscription(&mut tx, webhook_id, id)
            .await?
            .ok_or(ServiceError::NotFound("Webhook subscription not found"))?;

        let event = match input.event {
            Some(slug) => Self::parse_event(&slug)?,
            None => current.event,
        };
        // Changing the event must never silently discard filters and broaden the subscription.
        let filters = Self::validate_filters(&event, input.filters.resolve(Some(current.filters)))?;
        let row = subscription::update_subscription(
            &mut tx,
            webhook_id,
            id,
            UpdateSubscription {
                event: &event,
                filters,
            },
        )
        .await?;
        self.commit_change(
            tx,
            principal,
            webhook_id,
            "webhook.subscription_updated",
            json!({"subscription_id": id.to_string(), "event": event}),
        )
        .await?;
        Ok(row)
    }

    pub async fn delete_subscription(
        &self,
        principal: &Principal,
        webhook_id: i64,
        id: i64,
    ) -> Result<(), ServiceError> {
        let mut tx = self
            .begin_change(principal, Permission::WebhooksManage)
            .await?;
        Self::lock_webhook(&mut tx, webhook_id).await?;
        if !subscription::delete_subscription(&mut tx, webhook_id, id).await? {
            return Err(ServiceError::NotFound("Webhook subscription not found"));
        }
        self.commit_change(
            tx,
            principal,
            webhook_id,
            "webhook.subscription_deleted",
            json!({"subscription_id": id.to_string()}),
        )
        .await
    }

    fn parse_event(slug: &str) -> Result<Event, ServiceError> {
        Event::from_slug(slug).ok_or(ServiceError::Validation("Unknown webhook event"))
    }

    fn validate_filters(event: &Event, filters: Option<Value>) -> Result<Value, ServiceError> {
        let Some(Value::Object(filters)) = filters else {
            return Err(ServiceError::Validation(
                "Webhook filters must be an object",
            ));
        };
        for (name, value) in &filters {
            let filter = EventFilter::deserialize(Value::String(name.clone()))
                .map_err(|_| ServiceError::Validation("Unknown webhook filter"))?;
            if !event.allowed_filters().contains(&filter) {
                return Err(ServiceError::Validation(
                    "Filter is not available for this event",
                ));
            }
            match filter {
                EventFilter::ApplicationId => {
                    if !value
                        .as_str()
                        .is_some_and(crate::services::instances::is_valid_remote_id)
                        || !filters.contains_key("instance_id")
                    {
                        return Err(ServiceError::Validation(
                            "Choose an instance and a valid application",
                        ));
                    }
                }
                EventFilter::Path => {
                    if !value.as_str().is_some_and(|path| {
                        !path.trim().is_empty()
                            && path.len() <= 1024
                            && !path.chars().any(char::is_control)
                    }) {
                        return Err(ServiceError::Validation(
                            "Provide a file path of up to 1024 bytes",
                        ));
                    }
                }
                _ => {
                    Snowflake::deserialize(value).map_err(|_| {
                        ServiceError::Validation(
                            "Webhook filter IDs must be positive decimal strings",
                        )
                    })?;
                }
            }
        }
        Ok(Value::Object(filters))
    }
}

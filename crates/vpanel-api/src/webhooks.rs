mod audit;
pub mod events;
pub mod sender;
pub mod signing;
pub mod worker;

use self::events::Event;
use crate::{
    db::{
        Transaction,
        webhooks::{delivery, subscription},
    },
    services::ids::{IdError, IdService},
};
use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    #[error("Could not allocate a webhook ID")]
    Id(#[from] IdError),
    #[error("Could not queue webhook deliveries")]
    Database(#[from] sqlx::Error),
}

#[derive(Clone)]
pub struct WebhookPublisher {
    ids: IdService,
}

impl WebhookPublisher {
    pub fn new(ids: IdService) -> Self {
        Self { ids }
    }

    pub async fn user_created(
        &self,
        tx: &mut Transaction<'_>,
        user_id: i64,
    ) -> Result<(), PublishError> {
        self.user_event(tx, Event::UserCreated, user_id).await
    }

    pub async fn user_event(
        &self,
        tx: &mut Transaction<'_>,
        event: Event,
        user_id: i64,
    ) -> Result<(), PublishError> {
        self.publish(tx, event, json!({ "user_id": user_id.to_string() }))
            .await
    }

    pub async fn instance_event(
        &self,
        tx: &mut Transaction<'_>,
        event: Event,
        instance_id: i64,
        vnode_id: i64,
    ) -> Result<(), PublishError> {
        let data = json!({
            "instance_id": instance_id.to_string(),
            "vnode_id": vnode_id.to_string(),
        });
        self.publish(tx, event, data).await
    }

    // A successful vNode operation cannot be rolled back. Don't suggest a retry
    // of a destructive operation when it was only the notification that failed.
    pub async fn after_remote_change(&self, pool: &sqlx::PgPool, event: Event, data: Value) {
        let queued: Result<(), PublishError> = async {
            let mut tx = pool.begin().await?;
            self.publish(&mut tx, event, data).await?;
            tx.commit().await?;
            Ok(())
        }
        .await;
        if let Err(error) = queued {
            tracing::error!(%error, event = event.as_str(), "Could not queue webhook after vNode change");
        }
    }

    // The caller commits both the change and its deliveries in one transaction.
    pub(crate) async fn publish(
        &self,
        tx: &mut Transaction<'_>,
        event: Event,
        data: Value,
    ) -> Result<(), PublishError> {
        let matches = subscription::find_matching_subscriptions(tx, &event, &data).await?;
        if matches.is_empty() {
            return Ok(());
        }

        let event_id = self.ids.next()?;
        for subscription in matches {
            delivery::enqueue_delivery(
                tx,
                delivery::NewDelivery {
                    id: self.ids.next()?,
                    event_id,
                    subscription_id: subscription.id,
                    event: &event,
                    filters: &subscription.filters,
                    payload: &data,
                },
            )
            .await?;
        }
        Ok(())
    }
}

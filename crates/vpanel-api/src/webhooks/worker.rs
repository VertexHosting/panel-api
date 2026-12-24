use super::{
    sender::{WebhookResponse, WebhookSendError, WebhookSender},
    signing::WebhookSigner,
};
use crate::{
    db::webhooks::delivery::{self, ClaimedDelivery, DeliveryOutcome},
    services::encryption::EncryptionService,
};
use sqlx::{PgPool, postgres::PgListener};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{Notify, oneshot},
    task::{JoinHandle, JoinSet},
    time::{sleep, timeout},
};

const MAX_IN_FLIGHT: usize = 4;
const POLL_INTERVAL: Duration = Duration::from_secs(2);
const RETRY_SECONDS: &[u64] = &[5, 30, 120, 600, 3600, 21600];

pub struct WebhookWorker {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl WebhookWorker {
    pub fn start(pool: PgPool, database_url: String, encryption: EncryptionService) -> Self {
        let (stop, shutdown) = oneshot::channel();
        let task = tokio::spawn(async move {
            let sender = Arc::new(WebhookSender::new(WebhookSigner::new(encryption)));
            let wake = Notify::new();
            let mut active = JoinSet::new();

            tokio::select! {
                _ = shutdown => {}
                _ = Self::listen(&database_url, &wake) => {}
                _ = Self::dispatch(&pool, &sender, &wake, &mut active) => {}
            }

            // Stop claiming new rows, but allow in-flight attempts to save their results.
            while let Some(result) = active.join_next().await {
                Self::check_task(result);
            }
        });
        Self { stop, task }
    }

    pub async fn shutdown(mut self) {
        let _ = self.stop.send(());
        match timeout(Duration::from_secs(20), &mut self.task).await {
            Ok(result) => Self::check_task(result),
            Err(_) => {
                tracing::warn!(
                    "Webhook shutdown timed out, unfinished deliveries will be reclaimed"
                );
                self.task.abort();
                let _ = self.task.await;
            }
        }
    }

    // LISTEN holds a dedicated connection so even a one-connection API pool can make progress.
    async fn listen(database_url: &str, wake: &Notify) {
        loop {
            if Self::receive_notifications(database_url, wake)
                .await
                .is_err()
            {
                tracing::warn!("Webhook notifications unavailable, continuing to poll the queue");
                sleep(Duration::from_secs(10)).await;
            }
        }
    }

    async fn receive_notifications(database_url: &str, wake: &Notify) -> Result<(), sqlx::Error> {
        let mut listener = PgListener::connect(database_url).await?;
        listener.listen(delivery::DELIVERY_CHANNEL).await?;
        wake.notify_one();
        loop {
            listener.recv().await?;
            wake.notify_one();
        }
    }

    async fn dispatch(
        pool: &PgPool,
        sender: &Arc<WebhookSender>,
        wake: &Notify,
        active: &mut JoinSet<()>,
    ) {
        loop {
            while active.len() < MAX_IN_FLIGHT {
                let claim = match delivery::claim_delivery(pool).await {
                    Ok(Some(claim)) => claim,
                    Ok(None) => break,
                    Err(error) => {
                        tracing::warn!(%error, "Could not claim webhook delivery");
                        sleep(POLL_INTERVAL).await;
                        break;
                    }
                };
                let pool = pool.clone();
                let sender = Arc::clone(sender);
                active.spawn(async move { Self::deliver(&pool, &sender, claim).await });
            }

            // A retry becoming due produces no NOTIFY. Poll even if the listener is healthy.
            tokio::select! {
                Some(result) = active.join_next(), if !active.is_empty() => Self::check_task(result),
                _ = wake.notified(), if active.len() < MAX_IN_FLIGHT => {}
                _ = sleep(POLL_INTERVAL) => {}
            }
        }
    }

    async fn deliver(pool: &PgPool, sender: &WebhookSender, claim: ClaimedDelivery) {
        let id = claim.delivery.id;
        let attempt = claim.delivery.attempts;
        let outcome = if attempt as usize > RETRY_SECONDS.len() + 1 {
            // Previous workers may have crashed after sending but before recording a result.
            DeliveryOutcome::Failed {
                http_status: None,
                error: "Delivery attempts exhausted",
            }
        } else {
            Self::outcome(attempt, sender.send(&claim).await)
        };

        match claim.finish(pool, outcome).await {
            Ok(true) => {}
            Ok(false) => tracing::debug!(id, attempt, "Webhook claim is no longer current"),
            Err(error) => tracing::warn!(id, attempt, %error, "Could not record webhook outcome"),
        }
    }

    fn outcome(
        attempt: i32,
        result: Result<WebhookResponse, WebhookSendError>,
    ) -> DeliveryOutcome<'static> {
        let (http_status, error, retryable, retry_after) = match result {
            Ok(response) => {
                let status = response.status;
                let code = status.as_u16() as i16;
                if status.is_success() {
                    return DeliveryOutcome::Delivered { http_status: code };
                }
                let retryable = status.is_server_error() || matches!(code, 408 | 425 | 429);
                (
                    Some(code),
                    "Endpoint returned a non-success status",
                    retryable,
                    response.retry_after,
                )
            }
            Err(error) => {
                let (message, retryable) = match error {
                    WebhookSendError::Dns => ("Could not resolve webhook hostname", true),
                    WebhookSendError::Timeout => ("Webhook request timed out", true),
                    WebhookSendError::Connection => ("Webhook connection failed", true),
                    WebhookSendError::Signing(_) => ("Could not sign webhook request", false),
                    WebhookSendError::Serialization => {
                        ("Could not serialize webhook payload", false)
                    }
                    WebhookSendError::InvalidDestination => {
                        ("Webhook destination was blocked", false)
                    }
                };
                (None, message, retryable, None)
            }
        };

        if retryable && let Some(seconds) = RETRY_SECONDS.get(attempt as usize - 1) {
            let requested = retry_after
                .unwrap_or_default()
                .min(Duration::from_secs(86400));
            let delay = Duration::from_secs(*seconds).max(requested);
            return DeliveryOutcome::Retry {
                http_status,
                error,
                delay,
            };
        }
        DeliveryOutcome::Failed { http_status, error }
    }

    fn check_task(result: Result<(), tokio::task::JoinError>) {
        if let Err(error) = result {
            tracing::error!(%error, "Webhook worker task stopped unexpectedly");
        }
    }
}

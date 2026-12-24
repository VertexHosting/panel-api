mod resources;
mod subscriptions;

use crate::{
    db::{
        Transaction,
        webhooks::{self, NewWebhook, UpdateWebhook, delivery},
    },
    permissions::Permission,
    services::{
        context::{AuditEvent, ServiceContext, ServiceError, validation},
        encryption::EncryptionService,
        sessions::Principal,
    },
    types::patch::Patch,
    webhooks::{
        sender::{WebhookSendError, WebhookSender},
        signing::WebhookSigner,
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

pub use self::subscriptions::{CreateSubscriptionInput, UpdateSubscriptionInput};
pub use webhooks::{Webhook, delivery::Delivery, subscription::Subscription};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateWebhookInput {
    name: String,
    description: Option<String>,
    url: String,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateWebhookInput {
    name: Option<String>,
    #[serde(default)]
    description: Patch<String>,
    url: Option<String>,
    enabled: Option<bool>,
}

pub struct CreateWebhookResult {
    pub webhook: Webhook,
    pub signing_secret: Zeroizing<String>,
}

pub struct WebhookService {
    context: ServiceContext,
    signer: WebhookSigner,
}

impl WebhookService {
    pub fn new(context: ServiceContext, encryption: EncryptionService) -> Self {
        Self {
            context,
            signer: WebhookSigner::new(encryption),
        }
    }

    pub async fn list_webhooks(
        &self,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<Webhook>, ServiceError> {
        let mut tx = self.context.pool().begin().await?;
        let rows = webhooks::list_webhooks(&mut tx, before, limit).await?;
        tx.commit().await?;
        Ok(rows)
    }

    pub async fn get_webhook(&self, id: i64) -> Result<Webhook, ServiceError> {
        let mut tx = self.context.pool().begin().await?;
        let webhook = Self::require_webhook(&mut tx, id).await?;
        tx.commit().await?;
        Ok(webhook)
    }

    pub async fn create_webhook(
        &self,
        principal: &Principal,
        input: CreateWebhookInput,
    ) -> Result<CreateWebhookResult, ServiceError> {
        let name = Self::validate_name(&input.name)?;
        let description = validation::description(input.description)?;
        let url = Self::validate_url(&input.url).await?;
        let mut tx = self
            .begin_change(principal, Permission::WebhooksManage)
            .await?;
        let id = self.context.next_id()?;
        let secret = self.signer.generate_secret(id, url)?;

        let webhook = webhooks::create_webhook(
            &mut tx,
            NewWebhook {
                id,
                name,
                description: description.as_deref(),
                enabled: input.enabled.unwrap_or(true),
                url,
                signing_secret_encrypted: &secret.encrypted,
                created_by: principal.user_id(),
            },
        )
        .await?;

        self.commit_change(
            tx,
            principal,
            id,
            "webhook.created",
            json!({"enabled": webhook.enabled}),
        )
        .await?;
        Ok(CreateWebhookResult {
            webhook,
            signing_secret: secret.plaintext,
        })
    }

    pub async fn update_webhook(
        &self,
        principal: &Principal,
        id: i64,
        input: UpdateWebhookInput,
    ) -> Result<Webhook, ServiceError> {
        if input.name.is_none()
            && input.url.is_none()
            && input.enabled.is_none()
            && !input.description.changed()
        {
            return Err(ServiceError::Validation("No webhook changes provided"));
        }

        // Resolve DNS before taking a lock on the webhook.
        let new_url = match &input.url {
            Some(url) => Some(Self::validate_url(url).await?),
            None => None,
        };
        let mut tx = self
            .begin_change(principal, Permission::WebhooksManage)
            .await?;
        let current = Self::lock_webhook(&mut tx, id).await?;
        let name = Self::validate_name(input.name.as_deref().unwrap_or(&current.name))?;
        let description = validation::description(input.description.resolve(current.description))?;
        let enabled = input.enabled.unwrap_or(current.enabled);
        let url = new_url.unwrap_or(&current.url);
        let destination_changed = url != current.url;

        if destination_changed {
            let encrypted = self.signer.rebind_secret(
                id,
                &current.url,
                url,
                &current.signing_secret_encrypted,
            )?;
            webhooks::set_webhook_secret(&mut tx, id, &encrypted).await?;
            delivery::cancel_pending_deliveries(&mut tx, id).await?;
        }

        let webhook = webhooks::update_webhook(
            &mut tx,
            id,
            UpdateWebhook {
                name,
                description: description.as_deref(),
                enabled,
                url,
            },
        )
        .await?;
        self.commit_change(
            tx,
            principal,
            id,
            "webhook.updated",
            json!({
                "enabled": enabled, "destination_changed": destination_changed
            }),
        )
        .await?;
        Ok(webhook)
    }

    pub async fn rotate_webhook_secret(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<Zeroizing<String>, ServiceError> {
        let mut tx = self
            .begin_change(principal, Permission::WebhooksSecrets)
            .await?;
        let current = Self::lock_webhook(&mut tx, id).await?;
        let secret = self.signer.generate_secret(id, &current.url)?;
        webhooks::set_webhook_secret(&mut tx, id, &secret.encrypted).await?;
        self.commit_change(tx, principal, id, "webhook.secret_rotated", json!({}))
            .await?;
        Ok(secret.plaintext)
    }

    pub async fn delete_webhook(&self, principal: &Principal, id: i64) -> Result<(), ServiceError> {
        let mut tx = self
            .begin_change(principal, Permission::WebhooksManage)
            .await?;
        if !webhooks::delete_webhook(&mut tx, id).await? {
            return Err(ServiceError::NotFound("Webhook not found"));
        }
        self.commit_change(tx, principal, id, "webhook.deleted", json!({}))
            .await
    }

    pub async fn list_deliveries(
        &self,
        webhook_id: i64,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<Delivery>, ServiceError> {
        let mut tx = self.context.pool().begin().await?;
        Self::require_webhook(&mut tx, webhook_id).await?;
        let rows = delivery::list_deliveries(&mut tx, webhook_id, before, limit).await?;
        tx.commit().await?;
        Ok(rows)
    }

    pub async fn get_delivery(&self, webhook_id: i64, id: i64) -> Result<Delivery, ServiceError> {
        let mut tx = self.context.pool().begin().await?;
        let delivery = delivery::get_delivery(&mut tx, webhook_id, id)
            .await?
            .ok_or(ServiceError::NotFound("Webhook delivery not found"))?;
        tx.commit().await?;
        Ok(delivery)
    }

    async fn begin_change(
        &self,
        principal: &Principal,
        permission: Permission,
    ) -> Result<Transaction<'_>, ServiceError> {
        let (tx, actor) = self
            .context
            .access
            .begin_admin_transaction(principal, permission)
            .await?;
        actor.require(Permission::WebhooksView)?;
        Ok(tx)
    }

    async fn commit_change(
        &self,
        mut tx: Transaction<'_>,
        principal: &Principal,
        id: i64,
        action: &'static str,
        details: Value,
    ) -> Result<(), ServiceError> {
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *principal,
                    resource: "webhook",
                    resource_id: id,
                    action,
                    details,
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn require_webhook(tx: &mut Transaction<'_>, id: i64) -> Result<Webhook, ServiceError> {
        webhooks::get_webhook(tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Webhook not found"))
    }

    async fn lock_webhook(tx: &mut Transaction<'_>, id: i64) -> Result<Webhook, ServiceError> {
        webhooks::lock_webhook(tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Webhook not found"))
    }

    fn validate_name(name: &str) -> Result<&str, ServiceError> {
        let name = name.trim();
        if !(1..=300).contains(&name.chars().count()) || name.chars().any(char::is_control) {
            return Err(ServiceError::Validation(
                "Webhook name must contain 1–300 characters without control characters",
            ));
        }
        Ok(name)
    }

    async fn validate_url(url: &str) -> Result<&str, ServiceError> {
        let url = url.trim();
        match WebhookSender::validate_destination(url).await {
            Ok(()) => Ok(url),
            Err(WebhookSendError::Dns | WebhookSendError::Timeout) => Err(
                ServiceError::Validation("Could not resolve webhook hostname"),
            ),
            Err(_) => Err(ServiceError::Validation(
                "Use a public HTTPS URL without credentials or a fragment",
            )),
        }
    }
}

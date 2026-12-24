use crate::db::webhooks::delivery::ClaimedDelivery;
use crate::services::encryption::{Context, EncryptionError, EncryptionService};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use hmac::{Hmac, KeyInit, Mac};
use reqwest::{Client, RequestBuilder};
use sha2::Sha256;
use zeroize::Zeroizing;

const SECRET_BYTES: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum WebhookSigningError {
    #[error("Could not generate a webhook signing secret")]
    Random(#[from] getrandom::Error),

    #[error("Could not encrypt or decrypt the webhook signing secret")]
    Encryption(#[from] EncryptionError),

    #[error("Invalid webhook signing secret")]
    InvalidSecret,
}

/// Store only the ciphertext. Show the formatted secret once on creation or rotation.
pub struct NewSigningSecret {
    pub encrypted: Vec<u8>,
    pub plaintext: Zeroizing<String>,
}

pub struct WebhookSigner {
    encryption: EncryptionService,
}

impl WebhookSigner {
    pub fn new(encryption: EncryptionService) -> Self {
        Self { encryption }
    }

    pub fn generate_secret(
        &self,
        webhook_id: i64,
        url: &str,
    ) -> Result<NewSigningSecret, WebhookSigningError> {
        let mut key = Zeroizing::new([0_u8; SECRET_BYTES]);
        getrandom::fill(key.as_mut())?;

        let context = Self::secret_context(webhook_id, url);
        let encrypted = self.encryption.encrypt(&context, key.as_ref())?;

        let mut plaintext = Zeroizing::new(String::from("whsec_"));
        STANDARD.encode_string(key.as_slice(), &mut plaintext);
        Ok(NewSigningSecret {
            encrypted,
            plaintext,
        })
    }

    pub fn rebind_secret(
        &self,
        webhook_id: i64,
        old_url: &str,
        new_url: &str,
        encrypted: &[u8],
    ) -> Result<Vec<u8>, EncryptionError> {
        let key = self
            .encryption
            .decrypt(&Self::secret_context(webhook_id, old_url), encrypted)?;
        self.encryption
            .encrypt(&Self::secret_context(webhook_id, new_url), &key)
    }

    /// Sign the exact JSON bytes sent to the receiver. This only builds the request.
    pub fn sign_request(
        &self,
        client: &Client,
        claim: &ClaimedDelivery,
        body: Vec<u8>,
    ) -> Result<RequestBuilder, WebhookSigningError> {
        let context = Self::secret_context(claim.webhook_id, &claim.url);
        let key = self
            .encryption
            .decrypt(&context, &claim.signing_secret_encrypted)?;
        if key.len() != SECRET_BYTES {
            return Err(WebhookSigningError::InvalidSecret);
        }

        // The delivery ID stays stable across retries. Each attempt gets its own timestamp.
        let id = claim.delivery.id.to_string();
        let timestamp = Utc::now().timestamp().to_string();

        // Standard Webhooks v1 signs "id.timestamp." followed by the raw body.
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&key).map_err(|_| WebhookSigningError::InvalidSecret)?;
        mac.update(format!("{id}.{timestamp}.").as_bytes());
        mac.update(&body);
        let signature = STANDARD.encode(mac.finalize().into_bytes());

        Ok(client
            .post(&claim.url)
            .header("content-type", "application/json")
            .header("webhook-id", id)
            .header("webhook-timestamp", timestamp)
            .header("webhook-signature", format!("v1,{signature}"))
            .body(body))
    }

    // Changing the destination requires re-encrypting the secret for the new URL.
    fn secret_context(webhook_id: i64, url: &str) -> Context<'_> {
        Context {
            purpose: "webhooks.signing_secret",
            record_id: webhook_id,
            binding: url,
        }
    }
}

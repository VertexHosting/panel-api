use super::{Email, Error, smtp};
use crate::{
    config::mail::{Delivery, MailConfig, RESEND_ENDPOINT},
    services::{encryption::EncryptionService, panel_settings},
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::time::Duration;

pub(super) const MAX_ATTEMPTS: u32 = 3;

#[derive(Serialize)]
struct Request<'a> {
    from: &'a str,
    to: [&'a str; 1],
    subject: &'a str,
    text: &'a str,
}

#[derive(Deserialize)]
struct SentEmail {
    id: String,
}

pub(super) struct Transport {
    client: Client,
    pool: PgPool,
    encryption: EncryptionService,
}

impl Transport {
    pub(super) fn new(pool: PgPool, encryption: EncryptionService) -> Result<Self, Error> {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        Ok(Self {
            client,
            pool,
            encryption,
        })
    }

    async fn settings(&self) -> crate::error::Result<MailConfig> {
        for attempt in 1..MAX_ATTEMPTS {
            match panel_settings::delivery(&self.pool, &self.encryption).await {
                Err(crate::error::Error::Database(_)) => {
                    tokio::time::sleep(Duration::from_secs(u64::from(attempt))).await;
                }
                result => return result,
            }
        }
        panel_settings::delivery(&self.pool, &self.encryption).await
    }

    pub(super) async fn deliver(&self, email: Email) {
        // Take one snapshot per delivery so retries keep the same message and credentials.
        let Ok(config) = self.settings().await else {
            tracing::error!("Could not load encrypted mail settings");
            return;
        };
        let Ok(mut link) = config.frontend_url.join(email.path) else {
            tracing::error!("Could not build frontend link");
            return;
        };
        link.set_fragment(Some(&format!("token={}", email.token.as_str())));
        let body = format!(
            "{}\n\n{link}\n\nIf you didn't request this, you can ignore this email.",
            email.description
        );
        let api_key = match config.delivery {
            Delivery::Disabled => return,
            Delivery::Resend(key) => key,
            Delivery::Smtp(server, password) => {
                match smtp::send(
                    &server,
                    password.as_ref().map(|p| p.as_str()),
                    &email,
                    config.sender_name,
                    &config.sender_address,
                    body,
                )
                .await
                {
                    Ok(()) => tracing::info!("Verification email accepted by SMTP"),
                    Err(reason) => {
                        tracing::error!(reason, "Could not deliver verification email over SMTP")
                    }
                }
                return;
            }
        };
        let sender = if config.sender_name.is_empty() {
            config.sender_address
        } else {
            format!("{} <{}>", config.sender_name, config.sender_address)
        };
        let request = Request {
            from: &sender,
            to: [&email.recipient],
            subject: &email.subject,
            text: &body,
        };

        for attempt in 1..=MAX_ATTEMPTS {
            match self.send(&request, &api_key, email.verification_id).await {
                Ok(id) => {
                    tracing::info!(email_id = id, "Verification email accepted by Resend");
                    return;
                }
                Err(error) if attempt < MAX_ATTEMPTS && retryable(&error) => {
                    tokio::time::sleep(Duration::from_secs(u64::from(attempt))).await;
                }
                Err(error) => {
                    // Provider bodies and raw tokens are never written to logs.
                    tracing::error!(%error, "Could not deliver verification email");
                    return;
                }
            }
        }
    }

    async fn send(
        &self,
        request: &Request<'_>,
        api_key: &str,
        verification_id: i64,
    ) -> Result<String, Error> {
        // Reuse the key on retries, including ambiguous network failures.
        let response = self
            .client
            .post(RESEND_ENDPOINT)
            .bearer_auth(api_key)
            .header("Idempotency-Key", format!("verification/{verification_id}"))
            .json(request)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(Error::Rejected(response.status()));
        }

        Ok(response.json::<SentEmail>().await?.id)
    }
}

fn retryable(error: &Error) -> bool {
    match error {
        Error::Request(_) => true,
        Error::Rejected(status) => {
            status.is_server_error() || *status == StatusCode::TOO_MANY_REQUESTS
        }
        _ => false,
    }
}

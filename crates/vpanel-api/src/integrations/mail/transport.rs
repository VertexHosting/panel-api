use super::{Email, Error};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};

const SEND_URL: &str = "https://api.resend.com/emails";
const MAX_ATTEMPTS: u32 = 3;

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
    api_key: Arc<str>,
    sender: String,
}

impl Transport {
    pub(super) fn new(api_key: String, sender: String) -> Result<Self, Error> {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        Ok(Self {
            client,
            api_key: Arc::from(api_key),
            sender,
        })
    }

    pub(super) async fn deliver(&self, email: Email) {
        for attempt in 1..=MAX_ATTEMPTS {
            match self.send(&email).await {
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

    async fn send(&self, email: &Email) -> Result<String, Error> {
        let request = Request {
            from: &self.sender,
            to: [&email.recipient],
            subject: &email.subject,
            text: &email.body,
        };

        // Reuse the key on retries, including ambiguous network failures.
        let response = self
            .client
            .post(SEND_URL)
            .bearer_auth(self.api_key.as_ref())
            .header(
                "Idempotency-Key",
                format!("verification/{}", email.verification_id),
            )
            .json(&request)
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

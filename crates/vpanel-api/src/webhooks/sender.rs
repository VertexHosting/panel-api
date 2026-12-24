use super::events::Event;
use super::signing::{WebhookSigner, WebhookSigningError};
use crate::db::webhooks::delivery::ClaimedDelivery;
use chrono::{DateTime, Utc};
use reqwest::{Client, StatusCode, header::RETRY_AFTER};
use serde::Serialize;
use serde_json::Value;
use std::{net::IpAddr, time::Duration};
use tokio::{net::lookup_host, time::timeout};
use url::{Host, Url};

const DNS_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Serialize)]
struct WebhookMessage<'a> {
    #[serde(rename = "type")]
    event: &'a Event,
    event_id: String,
    timestamp: DateTime<Utc>,
    subscription_id: String,
    filters: &'a Value,
    data: &'a Value,
}

pub struct WebhookResponse {
    pub status: StatusCode,
    pub retry_after: Option<Duration>,
}

// Keep destination URLs, credentials and response bodies out of delivery errors.
#[derive(Debug, thiserror::Error)]
pub enum WebhookSendError {
    #[error("Webhook destination must be a public HTTPS URL without credentials or a fragment")]
    InvalidDestination,
    #[error("Could not resolve the webhook hostname")]
    Dns,
    #[error("Webhook request timed out")]
    Timeout,
    #[error("Could not connect to the webhook endpoint")]
    Connection,
    #[error("Could not serialize the webhook payload")]
    Serialization,
    #[error("Could not sign the webhook request")]
    Signing(#[from] WebhookSigningError),
}

pub struct WebhookSender {
    signer: WebhookSigner,
}

impl WebhookSender {
    pub fn new(signer: WebhookSigner) -> Self {
        Self { signer }
    }

    // Keep the admin preview on the same JSON format as real deliveries.
    pub fn example(event: &Event) -> Value {
        use super::events::EventFilter;
        const INSTANCE_ID: &str = "46";
        const VNODE_ID: &str = "2";

        let mut data = serde_json::json!({});
        for filter in event.allowed_filters() {
            let key = serde_json::json!(filter);
            let value = match filter {
                EventFilter::InstanceId => INSTANCE_ID,
                EventFilter::VNodeId => VNODE_ID,
                EventFilter::ApplicationId => "0123456789abcdef0123456789abcdef",
                EventFilter::Path => "/config/settings.toml",
                _ => "23",
            };
            data[key.as_str().expect("filter names serialize as strings")] =
                serde_json::json!(value);
        }
        match event {
            Event::UserCreated => data["user_id"] = serde_json::json!("23"),
            Event::InstanceCreated
            | Event::InstanceImported
            | Event::InstanceRegistrationRequested => {
                data["instance_id"] = serde_json::json!(INSTANCE_ID)
            }
            Event::ApplicationCreated => {
                data["application_id"] = serde_json::json!("0123456789abcdef0123456789abcdef")
            }
            Event::VNodeCreated => data["vnode_id"] = serde_json::json!(VNODE_ID),
            Event::WorkspaceCreated => data["workspace_id"] = serde_json::json!("12"),
            Event::RoleCreated => data["role_id"] = serde_json::json!("32"),
            Event::LocationCreated => data["location_id"] = serde_json::json!("9"),
            Event::PanelConfigCreated => data["preset_id"] = serde_json::json!("16"),
            Event::WebhookCreated => data["webhook_id"] = serde_json::json!("18"),
            Event::BlueprintUploaded => data["blueprint_id"] = serde_json::json!("19"),
            Event::ThemeImported => data["theme_id"] = serde_json::json!("20"),
            Event::ExtensionInstalled => data["extension_id"] = serde_json::json!("21"),
            Event::PanelSettingsUpdated | Event::PanelSettingsSmtpRemoved => {
                data["panel_settings_id"] = serde_json::json!("1")
            }
            Event::ApiKeyCreated
            | Event::ApiKeyRevoked
            | Event::PanelApiKeyCreated
            | Event::PanelApiKeyRevoked => data["key_id"] = serde_json::json!("54"),
            _ => {}
        }
        serde_json::json!(WebhookMessage {
            event,
            event_id: "1001".into(),
            timestamp: Utc::now(),
            subscription_id: "101".into(),
            filters: &serde_json::json!({}),
            data: &data,
        })
    }

    /// Make one attempt. The worker decides which HTTP statuses warrant a retry.
    pub async fn send(&self, claim: &ClaimedDelivery) -> Result<WebhookResponse, WebhookSendError> {
        let client = Self::pinned_client(&claim.url).await?;
        let delivery = &claim.delivery;
        let message = WebhookMessage {
            event: &delivery.event,
            event_id: delivery.event_id.to_string(),
            timestamp: delivery.created_at,
            subscription_id: delivery.subscription_id.to_string(),
            filters: &delivery.filters,
            data: &delivery.payload,
        };

        let body = serde_json::to_vec(&message).map_err(|_| WebhookSendError::Serialization)?;
        let request = self.signer.sign_request(&client, claim, body)?;
        let response = request.send().await.map_err(|error| {
            if error.is_timeout() {
                WebhookSendError::Timeout
            } else {
                WebhookSendError::Connection
            }
        })?;

        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(Self::retry_after);
        Ok(WebhookResponse {
            status: response.status(),
            retry_after,
        })
    }

    /// Validate at configuration time and check DNS again on every delivery attempt.
    pub async fn validate_destination(destination: &str) -> Result<(), WebhookSendError> {
        Self::pinned_client(destination).await?;
        Ok(())
    }

    fn retry_after(value: &str) -> Option<Duration> {
        if let Ok(seconds) = value.trim().parse::<u64>() {
            return Some(Duration::from_secs(seconds));
        }
        let date = DateTime::parse_from_rfc2822(value).ok()?;
        date.signed_duration_since(Utc::now()).to_std().ok()
    }

    async fn pinned_client(destination: &str) -> Result<Client, WebhookSendError> {
        if destination.len() > 2048 || destination.chars().any(char::is_control) {
            return Err(WebhookSendError::InvalidDestination);
        }
        let url = Url::parse(destination).map_err(|_| WebhookSendError::InvalidDestination)?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.port() == Some(0)
        {
            return Err(WebhookSendError::InvalidDestination);
        }

        let mut builder = Client::builder()
            .https_only(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(REQUEST_TIMEOUT);

        match url.host() {
            Some(Host::Domain(host)) => {
                let port = url.port().unwrap_or(443);
                let addresses: Vec<_> = timeout(DNS_TIMEOUT, lookup_host((host, port)))
                    .await
                    .map_err(|_| WebhookSendError::Timeout)?
                    .map_err(|_| WebhookSendError::Dns)?
                    .collect();
                if addresses.is_empty() {
                    return Err(WebhookSendError::Dns);
                }
                for address in &addresses {
                    if !Self::public_address(address.ip()) {
                        return Err(WebhookSendError::InvalidDestination);
                    }
                }

                // Connect to the checked addresses while keeping the hostname for TLS.
                builder = builder.resolve_to_addrs(host, &addresses);
            }
            Some(Host::Ipv4(ip)) if Self::public_address(ip.into()) => {}
            Some(Host::Ipv6(ip)) if Self::public_address(ip.into()) => {}
            _ => return Err(WebhookSendError::InvalidDestination),
        }

        builder.build().map_err(|_| WebhookSendError::Connection)
    }

    fn public_address(address: IpAddr) -> bool {
        match address.to_canonical() {
            IpAddr::V4(ip) => {
                if ip.is_private()
                    || ip.is_loopback()
                    || ip.is_link_local()
                    || ip.is_documentation()
                {
                    return false;
                }
                !matches!(
                    ip.octets(),
                    [0 | 224..=255, ..] // This network, multicast and reserved addresses
                        | [100, 64..=127, ..] // Shared address space
                        | [168, 63, 129, 16] // Azure platform services
                        | [192, 0, 0, _] // Protocol assignments
                        | [192, 88, 99, _] // 6to4 relay
                        | [198, 18..=19, ..] // Benchmarking
                )
            }
            IpAddr::V6(ip) => {
                // Limit IPv6 to global unicast (2000::/3), excluding special ranges.
                let [first, second, ..] = ip.segments();
                (0x2000..=0x3fff).contains(&first)
                    && !matches!(
                        (first, second),
                        (0x2001, 0..=0x01ff | 0x0db8) // Protocols and documentation
                            | (0x2002, _) // 6to4
                            | (0x3fff, 0..=0x0fff) // Documentation
                    )
            }
        }
    }
}

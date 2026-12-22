use super::ServiceError;
use crate::security::secret::SecretString;
use std::{net::IpAddr, time::Duration};
use url::{Host, Url};

pub fn label(value: &str) -> Result<String, ServiceError> {
    let value = value.trim();

    if !(2..=100).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(ServiceError::Validation(
            "Label must contain 2–100 characters without control characters",
        ));
    }

    Ok(value.to_owned())
}

pub fn description(value: Option<String>) -> Result<Option<String>, ServiceError> {
    match value {
        Some(value) => {
            let value = value.trim();

            if !(1..=5000).contains(&value.chars().count()) || value.contains('\0') {
                return Err(ServiceError::Validation(
                    "Description must contain 1–5000 characters",
                ));
            }

            Ok(Some(value.to_owned()))
        }
        None => Ok(None),
    }
}

pub fn color(value: Option<String>) -> Result<Option<String>, ServiceError> {
    match value {
        Some(value) if value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
            Ok(Some(value.to_ascii_uppercase()))
        }
        Some(_) => Err(ServiceError::Validation(
            "Color must be six hexadecimal characters without #",
        )),
        None => Ok(None),
    }
}

pub fn slug(value: &str) -> Result<String, ServiceError> {
    let value = value.trim();
    let valid_parts = value.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    });

    if !(2..=64).contains(&value.len()) || !valid_parts {
        return Err(ServiceError::Validation(
            "Slug must be 2–64 lowercase letters/digits, separated by single hyphens",
        ));
    }

    Ok(value.to_owned())
}

pub fn token(token: &SecretString) -> Result<(), ServiceError> {
    let value = token.expose();

    if value.is_empty()
        || value.len() > 4096
        || !value.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
    {
        return Err(ServiceError::Validation(
            "API token must contain 1–4096 visible ASCII characters without spaces; omit the Bearer prefix",
        ));
    }

    Ok(())
}

pub async fn endpoint(value: &str) -> Result<String, ServiceError> {
    if value.len() > 2048 || value.chars().any(char::is_control) {
        return Err(ServiceError::Validation(
            "Endpoint must be an HTTP(S) URL of at most 2048 bytes",
        ));
    }

    let url = Url::parse(value)
        .map_err(|_| ServiceError::Validation("Endpoint must be an absolute HTTP(S) URL"))?;

    if !matches!(url.scheme(), "https" | "http")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ServiceError::Validation(
            "Endpoint must be HTTP(S), without credentials, query or fragment",
        ));
    }

    if url.scheme() == "http" {
        require_private_http(&url).await?;
    }

    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub(crate) fn private_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let octets = address.octets();
            address.is_private()
                || address.is_loopback()
                || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        }
        IpAddr::V6(address) => {
            if let Some(mapped) = address.to_ipv4_mapped() {
                return private_address(IpAddr::V4(mapped));
            }

            address.is_loopback() || (address.segments()[0] & 0xfe00) == 0xfc00
        }
    }
}

async fn require_private_http(url: &Url) -> Result<(), ServiceError> {
    let allowed = match url.host() {
        Some(Host::Ipv4(address)) => private_address(IpAddr::V4(address)),
        Some(Host::Ipv6(address)) => private_address(IpAddr::V6(address)),
        Some(Host::Domain("localhost")) => true,
        Some(Host::Domain(host)) => {
            let port = url
                .port_or_known_default()
                .ok_or(ServiceError::Validation("Endpoint port is invalid"))?;
            let addresses = tokio::time::timeout(
                Duration::from_secs(2),
                tokio::net::lookup_host((host, port)),
            )
            .await
            .map_err(ServiceError::DnsTimeout)?
            .map_err(ServiceError::Dns)?;

            let addresses: Vec<_> = addresses.collect();
            !addresses.is_empty()
                && addresses
                    .iter()
                    .all(|address| private_address(address.ip()))
        }
        None => false,
    };

    if !allowed {
        return Err(ServiceError::Validation(
            "HTTP endpoints must resolve only to private, shared-network or loopback IPs; public endpoints require HTTPS",
        ));
    }

    Ok(())
}

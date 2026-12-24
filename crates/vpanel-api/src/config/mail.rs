mod smtp;

use super::setting;
use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use url::Url;
use zeroize::Zeroizing;

pub use smtp::{Security, SmtpConfig};

pub const RESEND_ENDPOINT: &str = "https://api.resend.com/emails";

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Provider {
    Resend,
    Smtp,
    Disabled,
}

pub enum Delivery {
    Resend(Zeroizing<String>),
    Smtp(SmtpConfig, Option<Zeroizing<String>>),
    Disabled,
}

pub struct MailConfig {
    pub delivery: Delivery,
    pub show_branding: bool,
    pub sender_address: String,
    pub sender_name: String,
    pub frontend_url: Url,
}

impl MailConfig {
    /// Environment values are read only while seeding an empty installation.
    pub fn load() -> Result<Self> {
        let delivery = match setting("MAIL_PROVIDER", "resend")?.as_str() {
            "resend" => {
                let key = Zeroizing::new(required("RESEND_API_KEY")?);
                validate_key(&key).map_err(AppError::Configuration)?;
                Delivery::Resend(key)
            }
            "smtp" => smtp::load()?,
            _ => {
                return Err(AppError::Configuration(
                    "MAIL_PROVIDER must be resend or smtp",
                ));
            }
        };

        let sender_address =
            address(&required("EMAIL_FROM_ADDRESS")?).map_err(AppError::Configuration)?;
        let sender_name =
            name(&setting("EMAIL_FROM_NAME", "Vertex")?).map_err(AppError::Configuration)?;
        let frontend_url = frontend(&setting("FRONTEND_URL", "http://localhost:3000/")?)
            .map_err(AppError::Configuration)?;

        Ok(Self {
            delivery,
            show_branding: true,
            sender_address,
            sender_name,
            frontend_url,
        })
    }
}

pub fn validate_key(value: &str) -> std::result::Result<(), &'static str> {
    if value.is_empty() || value.len() > 1024 || !value.bytes().all(|c| c.is_ascii_graphic()) {
        return Err("Enter a Resend API key without spaces or control characters");
    }
    Ok(())
}

pub fn address(value: &str) -> std::result::Result<String, &'static str> {
    if value.chars().any(char::is_control) {
        return Err("Invalid email sender address");
    }
    crate::security::email::normalize(value).ok_or("Enter a bare email sender address")
}

pub fn name(value: &str) -> std::result::Result<String, &'static str> {
    if value.chars().count() > 100
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | '\u{2028}' | '\u{2029}'))
    {
        return Err("Use a sender name up to 100 characters without angle brackets or line breaks");
    }
    Ok(value.trim().to_owned())
}

pub fn frontend(value: &str) -> std::result::Result<Url, &'static str> {
    if value.chars().any(char::is_control) || value.contains('\\') {
        return Err("Invalid frontend URL");
    }
    let value = value.trim();
    let Some((scheme, rest)) = value.split_once("://") else {
        return Err("Enter a full frontend URL");
    };
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return Err("Enter a full frontend URL");
    }
    if rest.starts_with('/')
        || rest
            .split('/')
            .next()
            .is_some_and(|host| host.contains('@'))
    {
        return Err("Enter a frontend URL without credentials");
    }
    let mut url = Url::parse(value).map_err(|_| "Enter a full frontend URL")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    let secure = url.scheme() == "https" || (url.scheme() == "http" && local);

    if !secure
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
    {
        return Err("Use HTTPS, or HTTP on localhost, without credentials, query or fragment");
    }

    // Treat a base path as a directory for account links.
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    if url.as_str().len() > 2048 {
        return Err("Frontend URL exceeds 2048 characters");
    }
    Ok(url)
}

fn required(name: &'static str) -> Result<String> {
    let value = setting(name, "")?;
    if value.trim().is_empty() {
        return Err(AppError::MissingConfiguration(name));
    }
    Ok(value)
}

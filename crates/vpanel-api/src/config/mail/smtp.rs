use super::{Delivery, required, setting};
use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    StartTls,
    Tls,
}

// Only non-secret fields belong in the settings JSON.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub username: String,
}

impl SmtpConfig {
    pub fn normalize(mut self) -> std::result::Result<Self, &'static str> {
        let host = self.host.trim();
        self.host = if let Ok(ip) = host.parse::<IpAddr>() {
            ip.to_string()
        } else {
            if host.len() > 253
                || host.split('.').any(|label| {
                    label.is_empty()
                        || label.len() > 63
                        || label.starts_with('-')
                        || label.ends_with('-')
                        || !label
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            {
                return Err("Enter a server hostname or IP address without a scheme or port");
            }
            host.to_ascii_lowercase()
        };

        if self.port == 0 {
            return Err("SMTP port must be between 1 and 65535");
        }
        if self.username.len() > 320
            || self.username.chars().any(char::is_control)
            || self.username != self.username.trim()
        {
            return Err("Invalid SMTP username");
        }
        Ok(self)
    }

    pub fn validate_password(
        &self,
        password: Option<&str>,
    ) -> std::result::Result<(), &'static str> {
        match password {
            None if !self.username.is_empty() => Err("Enter the password for this SMTP login"),
            Some(_) if self.username.is_empty() => {
                Err("Enter a username to use SMTP authentication")
            }
            Some(value)
                if value.is_empty()
                    || value.len() > 4096
                    || value.chars().any(char::is_control) =>
            {
                Err("Enter an SMTP password of up to 4096 bytes without control characters")
            }
            _ => Ok(()),
        }
    }

    pub fn binding(&self) -> String {
        let mode = match self.security {
            Security::StartTls => "starttls",
            Security::Tls => "tls",
        };
        format!("{mode}\0{}\0{}\0{}", self.host, self.port, self.username)
    }
}

pub(super) fn load() -> Result<Delivery> {
    let (security, port) = match setting("SMTP_SECURITY", "starttls")?.as_str() {
        "starttls" => (Security::StartTls, "587"),
        "tls" => (Security::Tls, "465"),
        _ => {
            return Err(AppError::Configuration(
                "SMTP_SECURITY must be starttls or tls",
            ));
        }
    };
    let config = SmtpConfig {
        host: required("SMTP_HOST")?,
        port: setting("SMTP_PORT", port)?
            .parse()
            .map_err(|_| AppError::Configuration("Invalid SMTP_PORT"))?,
        security,
        username: setting("SMTP_USERNAME", "")?,
    }
    .normalize()
    .map_err(AppError::Configuration)?;

    let password = Zeroizing::new(setting("SMTP_PASSWORD", "")?);
    let password = (!password.is_empty()).then_some(password);
    config
        .validate_password(password.as_ref().map(|p| p.as_str()))
        .map_err(AppError::Configuration)?;
    Ok(Delivery::Smtp(config, password))
}

use super::setting;
use crate::error::{Error, Result};
use url::Url;

#[derive(Clone)]
pub struct MailConfig {
    pub api_key: String,
    pub sender_address: String,
    pub sender_name: String,
    pub frontend_url: Url,
}

impl MailConfig {
    pub fn load() -> Result<Self> {
        let api_key = required("RESEND_API_KEY")?;
        let sender_address = crate::security::email::normalize(&required("EMAIL_FROM_ADDRESS")?)
            .ok_or(Error::Configuration(
                "EMAIL_FROM_ADDRESS must be a bare email address",
            ))?;

        let sender_name = setting("EMAIL_FROM_NAME", "Vertex")?;

        if sender_name
            .chars()
            .any(|character| matches!(character, '\r' | '\n' | '<' | '>'))
        {
            return Err(Error::Configuration(
                "EMAIL_FROM_NAME contains invalid characters",
            ));
        }

        let mut frontend_url = Url::parse(&setting("FRONTEND_URL", "http://localhost:3000/")?)
            .map_err(|_| Error::Configuration("FRONTEND_URL must be an absolute URL"))?;

        let local = matches!(
            frontend_url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        );
        let secure = frontend_url.scheme() == "https" || (frontend_url.scheme() == "http" && local);

        if !secure
            || !frontend_url.username().is_empty()
            || frontend_url.password().is_some()
            || frontend_url.query().is_some()
            || frontend_url.fragment().is_some()
        {
            return Err(Error::Configuration(
                "FRONTEND_URL must use HTTPS (HTTP is allowed on localhost), without credentials, query or fragment",
            ));
        }

        // Treat an optional frontend path as a directory for action links.
        if !frontend_url.path().ends_with('/') {
            let path = format!("{}/", frontend_url.path());
            frontend_url.set_path(&path);
        }

        Ok(Self {
            api_key,
            sender_address,
            sender_name,
            frontend_url,
        })
    }
}

fn required(name: &'static str) -> Result<String> {
    let value = setting(name, "")?;

    if value.trim().is_empty() {
        return Err(Error::MissingConfiguration(name));
    }

    Ok(value)
}

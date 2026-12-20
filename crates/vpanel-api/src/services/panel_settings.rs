mod credentials;
mod recovery;

pub use credentials::{delivery, initialize};
pub use recovery::set_frontend_url;

use crate::{
    config::mail::{self, Provider, SmtpConfig},
    db::panel_settings::{self, Settings},
    permissions::Permission,
    security::secret::SecretString,
    services::{
        context::{Change, Error, ServiceContext},
        encryption::EncryptionService,
        sessions::Principal,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    revision: String,
    frontend_url: Option<String>,
    email_from_address: Option<String>,
    email_from_name: Option<String>,
    resend_api_key: Option<SecretString>,
    mail_provider: Option<Provider>,
    smtp: Option<SmtpConfig>,
    smtp_password: Option<SecretString>,
    #[serde(default)]
    clear_smtp: bool,
}

// Only this projection can leave the API. Never serialize the database record.
#[derive(Serialize)]
pub struct Output {
    revision: String,
    frontend_url: String,
    email_from_address: String,
    email_from_name: String,
    mail_provider: Provider,
    resend_configured: bool,
    smtp: Option<SmtpConfig>,
    smtp_password_configured: bool,
}

impl From<Settings> for Output {
    fn from(settings: Settings) -> Self {
        Self {
            revision: settings.revision.to_string(),
            frontend_url: settings.frontend_url,
            email_from_address: settings.email_from_address,
            email_from_name: settings.email_from_name,
            mail_provider: settings.mail_provider,
            resend_configured: settings.resend_api_key_encrypted.is_some(),
            smtp: settings.smtp_config.map(|config| config.0),
            smtp_password_configured: settings.smtp_password_encrypted.is_some(),
        }
    }
}

pub struct SettingsService {
    context: ServiceContext,
    encryption: EncryptionService,
}

impl SettingsService {
    pub fn new(context: ServiceContext, encryption: EncryptionService) -> Self {
        Self {
            context,
            encryption,
        }
    }

    pub async fn current(&self) -> Result<Output, Error> {
        Ok(panel_settings::current(self.context.pool()).await?.into())
    }

    pub async fn check_smtp(&self, revision: &str) -> Result<(), Error> {
        let settings = panel_settings::current(self.context.pool()).await?;
        if settings.revision.to_string() != revision {
            return Err(Error::Conflict("Settings changed. Reload before checking."));
        }
        let (config, password) = credentials::load_smtp(&settings, &self.encryption)?;
        crate::integrations::mail::smtp::check(&config, password.as_ref().map(|p| p.as_str()))
            .await
            .map_err(Error::Validation)
    }

    pub async fn origin(&self) -> Result<String, Error> {
        let value = panel_settings::frontend_url(self.context.pool()).await?;
        let url = mail::frontend(&value).map_err(Error::Validation)?;
        Ok(url.origin().ascii_serialization())
    }

    pub async fn update(&self, user: &Principal, input: Update) -> Result<Output, Error> {
        let (mut tx, actor) = self
            .context
            .begin(user, Permission::PanelConfigView)
            .await?;

        if input.frontend_url.is_some() {
            actor.require(Permission::PanelConfigFrontendUrl)?;
        }
        if input.email_from_address.is_some() || input.email_from_name.is_some() {
            actor.require(Permission::PanelConfigEmail)?;
        }
        if input.resend_api_key.is_some() {
            actor.require(Permission::PanelConfigResendKey)?;
        }
        let editing_smtp = input.smtp.is_some() || input.smtp_password.is_some();
        if editing_smtp || input.clear_smtp {
            actor.require(Permission::PanelConfigSmtp)?;
        }
        if input.mail_provider.is_some() {
            actor.require(Permission::PanelConfigMailProvider)?;
        }

        let mut settings = panel_settings::current(&mut *tx).await?;
        if settings.revision.to_string() != input.revision {
            return Err(Error::Conflict("Settings changed. Reload before saving."));
        }

        let mut fields = Vec::new();
        if let Some(value) = input.frontend_url {
            let url = mail::frontend(&value).map_err(Error::Validation)?;
            super::extensions::hosting::check_separation(
                &url,
                settings.extension_origin.as_deref(),
            )
            .map_err(Error::Validation)?;
            settings.frontend_url = url.to_string();
            fields.push("frontend_url");
        }
        if let Some(value) = input.email_from_address {
            settings.email_from_address = mail::address(&value).map_err(Error::Validation)?;
            fields.push("email_from_address");
        }
        if let Some(value) = input.email_from_name {
            settings.email_from_name = mail::name(&value).map_err(Error::Validation)?;
            fields.push("email_from_name");
        }
        if let Some(value) = input.resend_api_key {
            mail::validate_key(value.expose()).map_err(Error::Validation)?;
            settings.resend_api_key_encrypted = Some(self.encryption.encrypt(
                &credentials::context(settings.id),
                value.expose().as_bytes(),
            )?);
            fields.push("resend_api_key");
        }
        if input.clear_smtp {
            if editing_smtp {
                return Err(Error::Validation("Cannot edit and remove SMTP together"));
            }
            if input.mail_provider.unwrap_or(settings.mail_provider) == Provider::Smtp {
                return Err(Error::Validation(
                    "Switch to Resend or turn off email before removing SMTP",
                ));
            }
            if settings.smtp_config.take().is_none() {
                return Err(Error::Conflict("SMTP is already removed"));
            }
            if settings.smtp_password_encrypted.take().is_some() {
                fields.push("smtp_password");
            }
            fields.push("smtp");
        } else if editing_smtp {
            let smtp = input
                .smtp
                .or_else(|| settings.smtp_config.as_deref().cloned())
                .ok_or(Error::Validation("Enter the SMTP server settings"))?;
            let password = input.smtp_password.as_ref().map(SecretString::expose);
            if password.is_some()
                || (smtp.username.is_empty() && settings.smtp_password_encrypted.is_some())
            {
                fields.push("smtp_password");
            }
            credentials::save_smtp(&mut settings, smtp, password, &self.encryption)?;
            fields.push("smtp");
        }
        if let Some(provider) = input.mail_provider {
            settings.mail_provider = provider;
            credentials::provider(provider, &settings, &self.encryption)?;
            fields.push("mail_provider");
        }

        if fields.is_empty() {
            return Err(Error::Validation("Choose a setting to update"));
        }
        settings.revision = panel_settings::update(&mut tx, &settings)
            .await?
            .ok_or(Error::Conflict("Settings changed. Reload before saving."))?;

        self.context
            .record(
                &mut tx,
                Change {
                    actor: *user,
                    resource: "panel_settings",
                    resource_id: settings.id,
                    action: if input.clear_smtp {
                        "panel_settings.smtp_removed"
                    } else {
                        "panel_settings.updated"
                    },
                    details: json!({"fields": fields}),
                },
            )
            .await?;

        tx.commit().await?;
        Ok(settings.into())
    }
}

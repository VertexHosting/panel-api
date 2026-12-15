mod credentials;
mod recovery;

pub use credentials::{delivery, initialize};
pub use recovery::set_frontend_url;

use crate::{
    config::mail,
    db::panel_settings::{self, Settings},
    permissions::Permission,
    services::{
        encryption::EncryptionService,
        inventory::{Change, Error, InventoryService},
        sessions::Principal,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    revision: String,
    frontend_url: Option<String>,
    email_from_address: Option<String>,
    email_from_name: Option<String>,
    resend_api_key: Option<String>,
}

// Only this projection can leave the API. Never serialize the database record.
#[derive(Serialize)]
pub struct Output {
    revision: String,
    frontend_url: String,
    email_from_address: String,
    email_from_name: String,
    resend_configured: bool,
}

impl From<Settings> for Output {
    fn from(settings: Settings) -> Self {
        Self {
            revision: settings.revision.to_string(),
            frontend_url: settings.frontend_url,
            email_from_address: settings.email_from_address,
            email_from_name: settings.email_from_name,
            resend_configured: !settings.resend_api_key_encrypted.is_empty(),
        }
    }
}

pub struct SettingsService {
    inventory: InventoryService,
    encryption: EncryptionService,
}

impl SettingsService {
    pub fn new(inventory: InventoryService, encryption: EncryptionService) -> Self {
        Self {
            inventory,
            encryption,
        }
    }

    pub async fn current(&self) -> Result<Output, Error> {
        Ok(panel_settings::current(self.inventory.pool()).await?.into())
    }

    pub async fn origin(&self) -> Result<String, Error> {
        let value = panel_settings::frontend_url(self.inventory.pool()).await?;
        let url = mail::frontend(&value).map_err(Error::Validation)?;
        Ok(url.origin().ascii_serialization())
    }

    pub async fn update(&self, user: &Principal, input: Update) -> Result<Output, Error> {
        let key = input.resend_api_key.map(Zeroizing::new);
        let (mut tx, actor) = self
            .inventory
            .begin(user, Permission::PanelConfigView)
            .await?;

        if input.frontend_url.is_some() {
            actor.require(Permission::PanelConfigFrontendUrl)?;
        }
        if input.email_from_address.is_some() || input.email_from_name.is_some() {
            actor.require(Permission::PanelConfigEmail)?;
        }
        if key.is_some() {
            actor.require(Permission::PanelConfigResendKey)?;
        }

        let mut settings = panel_settings::current(&mut *tx).await?;
        if settings.revision.to_string() != input.revision {
            return Err(Error::Conflict("Settings changed. Reload before saving."));
        }

        let mut fields = Vec::new();
        if let Some(value) = input.frontend_url {
            settings.frontend_url = mail::frontend(&value)
                .map_err(Error::Validation)?
                .to_string();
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
        if let Some(value) = key {
            mail::validate_key(&value).map_err(Error::Validation)?;
            settings.resend_api_key_encrypted = self
                .encryption
                .encrypt(&credentials::context(settings.id), value.as_bytes())?;
            fields.push("resend_api_key");
        }

        if fields.is_empty() {
            return Err(Error::Validation("Choose a setting to update"));
        }
        settings.revision = panel_settings::update(&mut tx, &settings)
            .await?
            .ok_or(Error::Conflict("Settings changed. Reload before saving."))?;

        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: user.user_id,
                    resource: "panel_settings",
                    resource_id: settings.id,
                    action: "panel_settings.updated",
                    details: json!({"fields": fields}),
                },
            )
            .await?;

        tx.commit().await?;
        Ok(settings.into())
    }
}

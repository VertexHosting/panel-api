use crate::{
    config::mail::{self, Delivery, MailConfig, Provider, SmtpConfig},
    db::panel_settings::{self, Settings},
    error::{Error, Result},
    services::{
        context::Error as SettingsError,
        encryption::{Context, EncryptionService},
        ids::IdService,
    },
};
use sqlx::{PgPool, types::Json};
use zeroize::Zeroizing;

pub(super) fn context(id: i64) -> Context<'static> {
    Context {
        purpose: "panel_settings.resend_api_key",
        record_id: id,
        binding: mail::RESEND_ENDPOINT,
    }
}

fn smtp_context(id: i64, binding: &str) -> Context<'_> {
    Context {
        purpose: "panel_settings.smtp_password",
        record_id: id,
        binding,
    }
}

pub(super) fn save_smtp(
    settings: &mut Settings,
    config: SmtpConfig,
    password: Option<&str>,
    encryption: &EncryptionService,
) -> std::result::Result<(), SettingsError> {
    let config = config.normalize().map_err(SettingsError::Validation)?;
    if password.is_none() && settings.smtp_config.as_deref() == Some(&config) {
        return Ok(());
    }

    // A changed destination must never inherit the previous server's login.
    config
        .validate_password(password)
        .map_err(SettingsError::Validation)?;
    settings.smtp_password_encrypted = password
        .map(|value| {
            encryption.encrypt(
                &smtp_context(settings.id, &config.binding()),
                value.as_bytes(),
            )
        })
        .transpose()?;
    settings.smtp_config = Some(Json(config));
    Ok(())
}

pub(super) fn load_smtp(
    settings: &Settings,
    encryption: &EncryptionService,
) -> std::result::Result<(SmtpConfig, Option<Zeroizing<String>>), SettingsError> {
    let config = settings
        .smtp_config
        .as_deref()
        .ok_or(SettingsError::Validation(
            "Configure SMTP before selecting it",
        ))?
        .clone()
        .normalize()
        .map_err(SettingsError::Validation)?;
    let password = settings
        .smtp_password_encrypted
        .as_deref()
        .map(|bytes| {
            decrypt(
                encryption,
                &smtp_context(settings.id, &config.binding()),
                bytes,
            )
        })
        .transpose()?;
    config
        .validate_password(password.as_ref().map(|p| p.as_str()))
        .map_err(SettingsError::Validation)?;
    Ok((config, password))
}

fn decrypt(
    encryption: &EncryptionService,
    context: &Context<'_>,
    bytes: &[u8],
) -> std::result::Result<Zeroizing<String>, SettingsError> {
    let clear = encryption.decrypt(context, bytes)?;
    let secret = std::str::from_utf8(&clear)
        .map_err(|_| SettingsError::Validation("Invalid stored email credential"))?;
    Ok(Zeroizing::new(secret.to_owned()))
}

pub(super) fn provider(
    provider: Provider,
    settings: &Settings,
    encryption: &EncryptionService,
) -> std::result::Result<Delivery, SettingsError> {
    match provider {
        Provider::Disabled => Ok(Delivery::Disabled),
        Provider::Resend => {
            let bytes =
                settings
                    .resend_api_key_encrypted
                    .as_deref()
                    .ok_or(SettingsError::Validation(
                        "Configure a Resend API key before selecting it",
                    ))?;
            let key = decrypt(encryption, &context(settings.id), bytes)?;
            mail::validate_key(&key).map_err(SettingsError::Validation)?;
            Ok(Delivery::Resend(key))
        }
        Provider::Smtp => {
            let (smtp, password) = load_smtp(settings, encryption)?;
            Ok(Delivery::Smtp(smtp, password))
        }
    }
}

pub async fn initialize(
    pool: &PgPool,
    ids: &IdService,
    encryption: &EncryptionService,
) -> Result<()> {
    let mut tx = pool.begin().await.map_err(Error::Database)?;
    if panel_settings::needs_seed(&mut tx)
        .await
        .map_err(Error::Database)?
    {
        let seed = MailConfig::load()?;
        let id = ids.next()?;
        let mut settings = Settings {
            id,
            frontend_url: seed.frontend_url.to_string(),
            extension_origin: None,
            email_from_address: seed.sender_address,
            email_from_name: seed.sender_name,
            mail_provider: Provider::Resend,
            resend_api_key_encrypted: None,
            smtp_config: None,
            smtp_password_encrypted: None,
            revision: 1,
        };

        match seed.delivery {
            Delivery::Disabled => {
                return Err(Error::Configuration(
                    "Initial account verification requires email",
                ));
            }
            Delivery::Resend(key) => {
                settings.resend_api_key_encrypted =
                    Some(encryption.encrypt(&context(id), key.as_bytes())?);
            }
            Delivery::Smtp(smtp, password) => {
                settings.mail_provider = Provider::Smtp;
                save_smtp(
                    &mut settings,
                    smtp,
                    password.as_ref().map(|p| p.as_str()),
                    encryption,
                )?;
            }
        }
        panel_settings::seed(&mut tx, &settings)
            .await
            .map_err(Error::Database)?;
    }
    tx.commit().await.map_err(Error::Database)?;

    // Verify both stored credentials before this replica can accept a provider switch.
    let settings = panel_settings::current(pool)
        .await
        .map_err(Error::Database)?;
    if settings.smtp_config.is_some() && settings.mail_provider != Provider::Smtp {
        provider(Provider::Smtp, &settings, encryption)?;
    }
    if settings.resend_api_key_encrypted.is_some() && settings.mail_provider != Provider::Resend {
        provider(Provider::Resend, &settings, encryption)?;
    }
    mail_config(settings, encryption)?;
    Ok(())
}

pub async fn delivery(pool: &PgPool, encryption: &EncryptionService) -> Result<MailConfig> {
    let settings = panel_settings::current(pool)
        .await
        .map_err(Error::Database)?;
    mail_config(settings, encryption)
}

fn mail_config(settings: Settings, encryption: &EncryptionService) -> Result<MailConfig> {
    Ok(MailConfig {
        delivery: provider(settings.mail_provider, &settings, encryption)?,
        sender_address: mail::address(&settings.email_from_address)
            .map_err(Error::Configuration)?,
        sender_name: mail::name(&settings.email_from_name).map_err(Error::Configuration)?,
        frontend_url: mail::frontend(&settings.frontend_url).map_err(Error::Configuration)?,
    })
}

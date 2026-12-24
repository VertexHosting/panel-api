use crate::{
    config::mail::{self, Delivery, MailConfig, Provider, SmtpConfig},
    db::panel_settings::{self, PanelSettings},
    error::{AppError, Result},
    services::{
        context::ServiceError,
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

pub(super) fn save_smtp(
    settings: &mut PanelSettings,
    config: SmtpConfig,
    password: Option<&str>,
    encryption: &EncryptionService,
) -> std::result::Result<(), ServiceError> {
    let config = config.normalize().map_err(ServiceError::Validation)?;
    if password.is_none() && settings.smtp_config.as_deref() == Some(&config) {
        return Ok(());
    }

    // A changed destination must never inherit the previous server's login.
    config
        .validate_password(password)
        .map_err(ServiceError::Validation)?;
    settings.smtp_password_encrypted = match password {
        Some(password) => Some(encryption.encrypt(
            &smtp_context(settings.id, &config.binding()),
            password.as_bytes(),
        )?),
        None => None,
    };
    settings.smtp_config = Some(Json(config));
    Ok(())
}

pub(super) fn load_smtp(
    settings: &PanelSettings,
    encryption: &EncryptionService,
) -> std::result::Result<(SmtpConfig, Option<Zeroizing<String>>), ServiceError> {
    let config = settings
        .smtp_config
        .as_deref()
        .ok_or(ServiceError::Validation(
            "Configure SMTP before selecting it",
        ))?
        .clone()
        .normalize()
        .map_err(ServiceError::Validation)?;
    let password = match settings.smtp_password_encrypted.as_deref() {
        Some(bytes) => Some(decrypt(
            encryption,
            &smtp_context(settings.id, &config.binding()),
            bytes,
        )?),
        None => None,
    };
    config
        .validate_password(password.as_ref().map(|p| p.as_str()))
        .map_err(ServiceError::Validation)?;
    Ok((config, password))
}

pub(super) fn provider(
    provider: Provider,
    settings: &PanelSettings,
    encryption: &EncryptionService,
) -> std::result::Result<Delivery, ServiceError> {
    match provider {
        Provider::Disabled => Ok(Delivery::Disabled),
        Provider::Resend => {
            let bytes =
                settings
                    .resend_api_key_encrypted
                    .as_deref()
                    .ok_or(ServiceError::Validation(
                        "Configure a Resend API key before selecting it",
                    ))?;
            let key = decrypt(encryption, &context(settings.id), bytes)?;
            mail::validate_key(&key).map_err(ServiceError::Validation)?;
            Ok(Delivery::Resend(key))
        }
        Provider::Smtp => {
            let (smtp, password) = load_smtp(settings, encryption)?;
            Ok(Delivery::Smtp(smtp, password))
        }
    }
}

pub async fn initialize_panel_settings(
    pool: &PgPool,
    ids: &IdService,
    encryption: &EncryptionService,
) -> Result<()> {
    let mut tx = pool.begin().await.map_err(AppError::Database)?;
    if panel_settings::panel_settings_need_seed(&mut tx)
        .await
        .map_err(AppError::Database)?
    {
        let seed = MailConfig::load()?;
        let id = ids.next()?;
        let mut settings = PanelSettings {
            id,
            show_branding: seed.show_branding,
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
                return Err(AppError::Configuration(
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
        panel_settings::seed_panel_settings(&mut tx, &settings)
            .await
            .map_err(AppError::Database)?;
    }
    tx.commit().await.map_err(AppError::Database)?;

    // Verify both stored credentials before this replica can accept a provider switch.
    let settings = panel_settings::get_panel_settings(pool)
        .await
        .map_err(AppError::Database)?;
    if settings.smtp_config.is_some() && settings.mail_provider != Provider::Smtp {
        provider(Provider::Smtp, &settings, encryption)?;
    }
    if settings.resend_api_key_encrypted.is_some() && settings.mail_provider != Provider::Resend {
        provider(Provider::Resend, &settings, encryption)?;
    }
    mail_config(settings, encryption)?;
    Ok(())
}

pub async fn load_mail_config(pool: &PgPool, encryption: &EncryptionService) -> Result<MailConfig> {
    let settings = panel_settings::get_panel_settings(pool)
        .await
        .map_err(AppError::Database)?;
    mail_config(settings, encryption)
}

fn smtp_context(id: i64, binding: &str) -> Context<'_> {
    Context {
        purpose: "panel_settings.smtp_password",
        record_id: id,
        binding,
    }
}

fn decrypt(
    encryption: &EncryptionService,
    context: &Context<'_>,
    bytes: &[u8],
) -> std::result::Result<Zeroizing<String>, ServiceError> {
    let clear = encryption.decrypt(context, bytes)?;
    let secret = std::str::from_utf8(&clear)
        .map_err(|_| ServiceError::Validation("Invalid stored email credential"))?;
    Ok(Zeroizing::new(secret.to_owned()))
}

fn mail_config(settings: PanelSettings, encryption: &EncryptionService) -> Result<MailConfig> {
    Ok(MailConfig {
        show_branding: settings.show_branding,
        delivery: provider(settings.mail_provider, &settings, encryption)?,
        sender_address: mail::address(&settings.email_from_address)
            .map_err(AppError::Configuration)?,
        sender_name: mail::name(&settings.email_from_name).map_err(AppError::Configuration)?,
        frontend_url: mail::frontend(&settings.frontend_url).map_err(AppError::Configuration)?,
    })
}

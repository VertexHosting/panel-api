use crate::{
    config::mail::{self, MailConfig},
    db::panel_settings::{self, Settings},
    error::{Error, Result},
    services::{
        encryption::{Context, EncryptionService},
        ids::IdService,
    },
};
use sqlx::PgPool;
use zeroize::Zeroizing;

pub(super) fn context(id: i64) -> Context<'static> {
    Context {
        purpose: "panel_settings.resend_api_key",
        record_id: id,
        binding: mail::RESEND_ENDPOINT,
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
        let settings = Settings {
            id,
            frontend_url: seed.frontend_url.to_string(),
            email_from_address: seed.sender_address,
            email_from_name: seed.sender_name,
            resend_api_key_encrypted: encryption.encrypt(&context(id), seed.api_key.as_bytes())?,
            revision: 1,
        };

        panel_settings::seed(&mut tx, &settings)
            .await
            .map_err(Error::Database)?;
    }
    tx.commit().await.map_err(Error::Database)?;

    // Fail startup if a replica is missing the key used by the shared installation.
    delivery(pool, encryption).await?;
    Ok(())
}

pub async fn delivery(pool: &PgPool, encryption: &EncryptionService) -> Result<MailConfig> {
    let settings = panel_settings::current(pool)
        .await
        .map_err(Error::Database)?;
    let decrypted =
        encryption.decrypt(&context(settings.id), &settings.resend_api_key_encrypted)?;
    let key = std::str::from_utf8(&decrypted)
        .map_err(|_| Error::Configuration("Invalid stored Resend key"))?;
    mail::validate_key(key).map_err(Error::Configuration)?;

    Ok(MailConfig {
        api_key: Zeroizing::new(key.to_owned()),
        sender_address: mail::address(&settings.email_from_address)
            .map_err(Error::Configuration)?,
        sender_name: mail::name(&settings.email_from_name).map_err(Error::Configuration)?,
        frontend_url: mail::frontend(&settings.frontend_url).map_err(Error::Configuration)?,
    })
}

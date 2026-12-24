use crate::{
    config::mail::{Provider, SmtpConfig},
    db::Transaction,
};
use sqlx::{Executor, PgPool, Postgres, types::Json};

#[derive(sqlx::FromRow)]
pub struct PanelSettings {
    pub id: i64,
    pub show_branding: bool,
    pub frontend_url: String,
    pub extension_origin: Option<String>,
    pub email_from_address: String,
    pub email_from_name: String,
    pub mail_provider: Provider,
    pub resend_api_key_encrypted: Option<Vec<u8>>,
    pub smtp_config: Option<Json<SmtpConfig>>,
    pub smtp_password_encrypted: Option<Vec<u8>>,
    pub revision: i64,
}

pub async fn get_panel_settings<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<PanelSettings, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, show_branding, frontend_url, extension_origin, email_from_address, email_from_name,
                mail_provider, resend_api_key_encrypted, smtp_config,
                smtp_password_encrypted, revision FROM panel_settings",
    )
    .fetch_one(executor)
    .await
}

// A browser request only needs the public URL. Keep credentials off that path.
pub async fn get_frontend_url(pool: &PgPool) -> Result<String, sqlx::Error> {
    sqlx::query_scalar("SELECT frontend_url FROM panel_settings")
        .fetch_one(pool)
        .await
}

// Read both origins in one snapshot without loading any email credentials.
pub async fn get_extension_host<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<(String, Option<String>, i64), sqlx::Error> {
    sqlx::query_as("SELECT frontend_url, extension_origin, revision FROM panel_settings")
        .fetch_one(executor)
        .await
}

pub async fn mail_enabled<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT mail_provider <> 'disabled' FROM panel_settings")
        .fetch_one(executor)
        .await
}

pub async fn panel_settings_need_seed(tx: &mut Transaction<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query("LOCK TABLE panel_settings IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut **tx)
        .await?;
    sqlx::query_scalar("SELECT NOT EXISTS (SELECT FROM panel_settings)")
        .fetch_one(&mut **tx)
        .await
}

pub async fn seed_panel_settings(
    tx: &mut Transaction<'_>,
    settings: &PanelSettings,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO panel_settings (id, frontend_url, email_from_address, email_from_name,
             resend_api_key_encrypted, mail_provider, smtp_config, smtp_password_encrypted, show_branding)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(settings.id)
    .bind(&settings.frontend_url)
    .bind(&settings.email_from_address)
    .bind(&settings.email_from_name)
    .bind(&settings.resend_api_key_encrypted)
    .bind(settings.mail_provider)
    .bind(&settings.smtp_config)
    .bind(&settings.smtp_password_encrypted)
    .bind(settings.show_branding)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn update_panel_settings(
    tx: &mut Transaction<'_>,
    settings: &PanelSettings,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE panel_settings SET frontend_url = $2, email_from_address = $3,
             email_from_name = $4, resend_api_key_encrypted = $5,
             mail_provider = $7, smtp_config = $8, smtp_password_encrypted = $9,
             extension_origin = $10, show_branding = $11, revision = revision + 1, updated_at = now()
         WHERE id = $1 AND revision = $6 RETURNING revision",
    )
    .bind(settings.id)
    .bind(&settings.frontend_url)
    .bind(&settings.email_from_address)
    .bind(&settings.email_from_name)
    .bind(&settings.resend_api_key_encrypted)
    .bind(settings.revision)
    .bind(settings.mail_provider)
    .bind(&settings.smtp_config)
    .bind(&settings.smtp_password_encrypted)
    .bind(&settings.extension_origin)
    .bind(settings.show_branding)
    .fetch_optional(&mut **tx)
    .await
}

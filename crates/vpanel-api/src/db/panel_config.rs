use super::Transaction;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Executor, PgPool, Postgres};

#[derive(Clone, Copy, Default, Deserialize, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    Desktop,
    Cloud,
    Studio,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct PublicConfig {
    pub panel_name: String,
    pub appearance: Appearance,
    pub theme_id: Option<String>,
    pub registration_enabled: bool,
    pub show_branding: bool,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub panel_name: String,
    pub appearance: Appearance,
    pub theme_id: Option<String>,
    pub registration_enabled: bool,
    pub active: bool,
    pub updated_at: DateTime<Utc>,
}

pub async fn initialize_panel_config(pool: &PgPool, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO vpanel_config (id, name, panel_name, active)
         SELECT $1, 'Default', 'vPanel', TRUE WHERE NOT EXISTS (SELECT FROM vpanel_config)
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_panel_config<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<PublicConfig, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.panel_name, p.appearance, p.theme_id::text, p.registration_enabled, s.show_branding
         FROM vpanel_config p CROSS JOIN panel_settings s WHERE p.active",
    )
    .fetch_one(executor)
    .await
}

// Hold the active setting through account creation, but never during password hashing.
pub async fn allow_registration(tx: &mut Transaction<'_>) -> Result<bool, sqlx::Error> {
    Ok(
        sqlx::query_scalar("SELECT registration_enabled FROM vpanel_config WHERE active FOR SHARE")
            .fetch_optional(&mut **tx)
            .await?
            .unwrap_or(false),
    )
}

pub async fn list_config_presets(pool: &PgPool) -> Result<Vec<Preset>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id::text, name, panel_name, appearance, theme_id::text, registration_enabled, active, updated_at
         FROM vpanel_config ORDER BY active DESC, lower(name)",
    )
    .fetch_all(pool)
    .await
}

pub async fn lock_config_preset(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Preset>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id::text, name, panel_name, appearance, theme_id::text, registration_enabled, active, updated_at
         FROM vpanel_config WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn create_config_preset(
    tx: &mut Transaction<'_>,
    id: i64,
    name: &str,
    panel_name: &str,
    registration_enabled: bool,
    appearance: Appearance,
    theme_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO vpanel_config (id, name, panel_name, registration_enabled, appearance, theme_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(name)
    .bind(panel_name)
    .bind(registration_enabled)
    .bind(appearance)
    .bind(theme_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn update_config_preset(
    tx: &mut Transaction<'_>,
    id: i64,
    name: &str,
    panel_name: &str,
    registration_enabled: bool,
    appearance: Appearance,
    theme_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE vpanel_config SET name = $2, panel_name = $3, registration_enabled = $4, appearance = $5, theme_id = $6,
         updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(name)
    .bind(panel_name)
    .bind(registration_enabled)
    .bind(appearance)
    .bind(theme_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn activate_config_preset(tx: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE vpanel_config SET active = FALSE WHERE active")
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE vpanel_config SET active = TRUE, updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn delete_config_preset(tx: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vpanel_config WHERE id = $1 AND NOT active")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

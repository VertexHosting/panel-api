use super::{Transaction, panel_config::Appearance};
use serde::Serialize;
use sqlx::PgPool;
use vertex_theme::Theme;

#[derive(sqlx::FromRow, Serialize)]
pub struct ThemeSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub appearance: Appearance,
    pub thumbnail: bool,
    pub size_bytes: i32,
}

#[derive(sqlx::FromRow)]
pub struct ThemeFile {
    pub filename: String,
    pub package: Vec<u8>,
}

#[derive(sqlx::FromRow)]
pub struct ThemeAsset {
    pub mime: String,
    pub content: Vec<u8>,
}

pub async fn list_themes(pool: &PgPool) -> Result<Vec<ThemeSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT t.id::text, name, author, version, appearance, octet_length(package) AS size_bytes,
            EXISTS (SELECT FROM theme_assets WHERE theme_id = t.id AND path = 'preview.png') AS thumbnail
         FROM themes t ORDER BY t.id DESC",
    ).fetch_all(pool).await
}

pub async fn insert_theme(
    tx: &mut Transaction<'_>,
    id: i64,
    filename: &str,
    package: &[u8],
    theme: &Theme,
) -> Result<(), sqlx::Error> {
    let manifest = &theme.manifest;
    sqlx::query(
        "INSERT INTO themes (id, name, author, version, appearance, filename, package, stylesheet)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(&manifest.name)
    .bind(&manifest.author)
    .bind(&manifest.version)
    .bind(&manifest.extends)
    .bind(filename)
    .bind(package)
    .bind(&theme.css)
    .execute(&mut **tx)
    .await?;

    insert_assets(tx, id, theme).await
}

pub async fn theme_in_use(pool: &PgPool, id: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM vpanel_config WHERE theme_id = $1)")
        .bind(id)
        .fetch_one(pool)
        .await
}

pub async fn replace_theme(
    tx: &mut Transaction<'_>,
    id: i64,
    expected: &str,
    filename: &str,
    package: &[u8],
    theme: &Theme,
) -> Result<bool, sqlx::Error> {
    // Preset assignment takes FOR KEY SHARE. Hold the conflicting lock before
    // checking references so no preset can start using an unreviewed revision.
    let revision: Option<String> = sqlx::query_scalar(
        "SELECT encode(sha256(package), 'hex') FROM themes WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    if revision.as_deref() != Some(expected) {
        return Ok(false);
    }

    let manifest = &theme.manifest;
    let result = sqlx::query(
        "UPDATE themes SET name = $2, author = $3, version = $4, appearance = $5,
            filename = $6, package = $7, stylesheet = $8
         WHERE id = $1 AND NOT EXISTS(SELECT FROM vpanel_config WHERE theme_id = $1)",
    )
    .bind(id)
    .bind(&manifest.name)
    .bind(&manifest.author)
    .bind(&manifest.version)
    .bind(&manifest.extends)
    .bind(filename)
    .bind(package)
    .bind(&theme.css)
    .execute(&mut **tx)
    .await?;
    if result.rows_affected() == 0 {
        return Ok(false);
    }
    sqlx::query("DELETE FROM theme_assets WHERE theme_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    insert_assets(tx, id, theme).await?;
    Ok(true)
}

pub async fn get_theme_file(pool: &PgPool, id: i64) -> Result<Option<ThemeFile>, sqlx::Error> {
    sqlx::query_as("SELECT filename, package FROM themes WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

// Public theme URLs stop working as soon as the preset is unpublished.
pub async fn get_theme_stylesheet(pool: &PgPool, id: i64) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT stylesheet FROM themes t JOIN vpanel_config p ON t.id = p.theme_id
         WHERE t.id = $1 AND p.active",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn get_theme_asset(
    pool: &PgPool,
    id: i64,
    path: &str,
) -> Result<Option<ThemeAsset>, sqlx::Error> {
    sqlx::query_as(
        "SELECT mime, content FROM theme_assets a JOIN vpanel_config p ON a.theme_id = p.theme_id
         WHERE a.theme_id = $1 AND a.path = $2 AND p.active",
    )
    .bind(id)
    .bind(path)
    .fetch_optional(pool)
    .await
}

pub async fn preview_theme(pool: &PgPool, id: i64) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT stylesheet FROM themes WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn get_theme_preview_asset(
    pool: &PgPool,
    id: i64,
    path: &str,
) -> Result<Option<ThemeAsset>, sqlx::Error> {
    sqlx::query_as("SELECT mime, content FROM theme_assets WHERE theme_id = $1 AND path = $2")
        .bind(id)
        .bind(path)
        .fetch_optional(pool)
        .await
}

pub async fn delete_theme(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("DELETE FROM themes WHERE id = $1 RETURNING name")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

pub async fn get_appearance(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Appearance>, sqlx::Error> {
    sqlx::query_scalar("SELECT appearance FROM themes WHERE id = $1 FOR KEY SHARE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

async fn insert_assets(
    tx: &mut Transaction<'_>,
    id: i64,
    theme: &Theme,
) -> Result<(), sqlx::Error> {
    for (path, asset) in &theme.assets {
        sqlx::query(
            "INSERT INTO theme_assets (theme_id, path, mime, content) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(path)
        .bind(asset.mime)
        .bind(&asset.bytes)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

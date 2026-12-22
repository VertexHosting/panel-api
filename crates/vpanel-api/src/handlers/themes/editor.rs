use super::{IMPORTS, Viewer, checked_upload};
use crate::{
    extractors::path::SnowflakePath,
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::{
    body::Bytes,
    extract::{Query, Request, State, rejection::QueryRejection},
    http::header,
    response::IntoResponse,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use multer::{Constraints, Multipart, SizeLimit};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::Duration};
use tokio::time::timeout;
use vertex_theme::{MAX_ENTRIES, MAX_EXPANDED, Manifest, Theme, css};

#[derive(Serialize)]
pub struct ThemeDocument {
    filename: String,
    manifest: Manifest,
    css: String,
    files: BTreeMap<String, String>,
    sha256: Option<String>,
    in_use: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeRevision {
    expected_sha256: String,
}

pub async fn open_theme_editor(
    user: Viewer,
    request: Request,
) -> Result<ApiResponse<ThemeDocument>, ApiError> {
    user.actor.require(Permission::ThemesImport)?;
    let (filename, _, theme) = checked_upload(request).await?;
    Ok(ApiResponse::ok(document(filename, theme, None, false)))
}

pub async fn edit_stored_theme(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<ThemeDocument>, ApiError> {
    user.actor.require(Permission::ThemesImport)?;
    user.actor.require(Permission::ThemesExport)?;
    let slot = IMPORTS.try_acquire().map_err(|_| ApiError::Unavailable)?;
    let file = state.services.themes.get_theme_file(id).await?;
    let in_use = state.services.themes.theme_in_use(id).await?;
    let draft = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let theme = Theme::read(&file.package).map_err(|e| ApiError::Theme(e.to_string()))?;
        let checksum = hex::encode(Sha256::digest(&file.package));
        Ok::<_, ApiError>(document(file.filename, theme, Some(checksum), in_use))
    })
    .await
    .map_err(|_| ApiError::Internal)??;
    Ok(ApiResponse::ok(draft))
}

pub async fn preview_theme_draft(
    user: Viewer,
    request: Request,
) -> Result<ApiResponse<Vec<css::Part>>, ApiError> {
    user.actor.require(Permission::ThemesImport)?;
    let (_, _, theme) = checked_upload(request).await?;
    let parts = css::parse(&theme.css).map_err(|e| ApiError::Theme(e.to_string()))?;
    Ok(ApiResponse::ok(parts))
}

pub async fn build_theme(user: Viewer, request: Request) -> Result<impl IntoResponse, ApiError> {
    user.actor.require(Permission::ThemesImport)?;
    let slot = IMPORTS.try_acquire().map_err(|_| ApiError::Unavailable)?;
    let files = timeout(Duration::from_secs(60), read_files(request))
        .await
        .map_err(|_| ApiError::BadRequest("Theme upload timed out"))??;
    let archive = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        vertex_theme::build(files)
    })
    .await
    .map_err(|_| ApiError::Internal)?
    .map_err(|error| ApiError::Theme(error.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"theme.vpt\"",
            ),
        ],
        archive,
    ))
}

pub async fn replace_theme(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    revision: Result<Query<ThemeRevision>, QueryRejection>,
    request: Request,
) -> Result<ApiResponse<()>, ApiError> {
    user.actor.require(Permission::ThemesImport)?;
    user.actor.require(Permission::ThemesExport)?;
    user.actor.require(Permission::ThemesUpdate)?;
    let Query(revision) =
        revision.map_err(|_| ApiError::BadRequest("Provide the original theme checksum"))?;
    let expected = revision.expected_sha256;
    if expected.len() != 64 || !expected.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(ApiError::BadRequest("Invalid theme checksum"));
    }
    let (filename, package, theme) = checked_upload(request).await?;
    state
        .services
        .themes
        .replace_theme(
            &user.actor.principal,
            id,
            &expected,
            &filename,
            &package,
            &theme,
        )
        .await?;
    Ok(ApiResponse::ok(()))
}

fn document(filename: String, theme: Theme, sha256: Option<String>, in_use: bool) -> ThemeDocument {
    let files = theme
        .assets
        .into_iter()
        .map(|(path, asset)| (path, STANDARD.encode(asset.bytes)))
        .collect();
    ThemeDocument {
        filename,
        manifest: theme.manifest,
        css: theme.source,
        files,
        sha256,
        in_use,
    }
}

fn field_error(error: multer::Error) -> ApiError {
    match error {
        multer::Error::FieldSizeExceeded { .. } | multer::Error::StreamSizeExceeded { .. } => {
            ApiError::PayloadTooLarge
        }
        _ => ApiError::BadRequest("Expected theme files as multipart form data"),
    }
}

async fn read_files(request: Request) -> Result<BTreeMap<String, Bytes>, ApiError> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let boundary = multer::parse_boundary(content_type).map_err(field_error)?;
    let sizes = SizeLimit::new()
        .whole_stream(MAX_EXPANDED + 128 * 1024)
        .per_field(5_000_000)
        .for_field("manifest.json", 8192)
        .for_field("theme.css", 512_000)
        .for_field("preview.png", 2_000_000);
    let mut fields = Multipart::with_constraints(
        request.into_body().into_data_stream(),
        boundary,
        Constraints::new().size_limit(sizes),
    );
    let mut files = BTreeMap::new();
    let mut remaining = MAX_EXPANDED;
    while let Some(field) = fields.next_field().await.map_err(field_error)? {
        let path = field.name().unwrap_or_default().to_owned();
        if path.is_empty() || path.len() > 200 || files.contains_key(&path) {
            return Err(ApiError::BadRequest("Invalid or duplicate theme path"));
        }
        let bytes = field.bytes().await.map_err(field_error)?;
        if files.len() >= MAX_ENTRIES || bytes.len() as u64 > remaining {
            return Err(ApiError::PayloadTooLarge);
        }
        remaining -= bytes.len() as u64;
        files.insert(path, bytes);
    }
    Ok(files)
}

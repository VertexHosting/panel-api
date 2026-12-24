pub mod editor;

use crate::{
    db::themes::{ThemeAsset, ThemeChoice, ThemeSummary},
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::{
    extract::{Path, Request, State, rejection::PathRejection},
    http::header,
    response::IntoResponse,
};
use multer::{Constraints, Multipart, SizeLimit};
use std::time::Duration;
use tokio::{sync::Semaphore, time::timeout};
use vertex_theme::{MAX_PACKAGE_BYTES, Theme};

static IMPORTS: Semaphore = Semaphore::const_new(2);

type Viewer = Require<{ Permission::ThemesView as u16 }>;
type ProfileViewer = Require<{ Permission::ProfileView as u16 }>;

type AssetPath = Result<Path<(i64, String)>, PathRejection>;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeAvailabilityRequest {
    user_selectable: bool,
    revision: i32,
}

pub async fn list_selectable_themes(
    State(state): State<AppState>,
    _: ProfileViewer,
) -> Result<ApiResponse<Vec<ThemeChoice>>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.themes.list_selectable_themes().await?,
    ))
}

pub async fn get_selectable_thumbnail(
    State(state): State<AppState>,
    _: ProfileViewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    Ok(content(
        state.services.themes.get_selectable_thumbnail(id).await?,
    ))
}

pub async fn set_theme_availability(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<ThemeAvailabilityRequest>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .themes
        .set_theme_availability(
            &user.actor.principal,
            id,
            input.revision,
            input.user_selectable,
        )
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn list_themes(
    State(state): State<AppState>,
    _: Viewer,
) -> Result<ApiResponse<Vec<ThemeSummary>>, ApiError> {
    Ok(ApiResponse::ok(state.services.themes.list_themes().await?))
}

pub async fn import_theme(
    State(state): State<AppState>,
    user: Viewer,
    request: Request,
) -> Result<ApiResponse<String>, ApiError> {
    user.actor.require(Permission::ThemesImport)?;
    let (filename, package, theme) = checked_upload(request).await?;
    let id = state
        .services
        .themes
        .import_theme(&user.actor.principal, &filename, &package, theme)
        .await?;
    Ok(ApiResponse::created(id))
}

pub async fn download_theme(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    user.actor.require(Permission::ThemesExport)?;
    let file = state.services.themes.get_theme_file(id).await?;
    let filename = url::form_urlencoded::byte_serialize(file.filename.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"theme.vpt\"; filename*=UTF-8''{filename}"),
            ),
        ],
        file.package,
    ))
}

pub async fn delete_theme(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .themes
        .delete_theme(&user.actor.principal, id)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn preview_theme(
    State(state): State<AppState>,
    _: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<vertex_theme::css::Part>>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.themes.preview_theme(id).await?,
    ))
}

pub async fn get_theme_thumbnail(
    State(state): State<AppState>,
    _: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    Ok(content(
        state
            .services
            .themes
            .get_theme_preview_asset(id, "preview.png")
            .await?,
    ))
}

pub async fn get_theme_preview_asset(
    State(state): State<AppState>,
    _: Viewer,
    path: AssetPath,
) -> Result<impl IntoResponse, ApiError> {
    let Path((id, path)) = path.map_err(|_| ApiError::BadRequest("Invalid asset path"))?;
    Ok(content(
        state
            .services
            .themes
            .get_theme_preview_asset(id, &format!("assets/{path}"))
            .await?,
    ))
}

pub async fn get_theme_stylesheet(
    State(state): State<AppState>,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    let css = state.services.themes.get_theme_stylesheet(id).await?;
    Ok(([(header::CONTENT_TYPE, "text/css; charset=utf-8")], css))
}

pub async fn get_theme_asset(
    State(state): State<AppState>,
    path: AssetPath,
) -> Result<impl IntoResponse, ApiError> {
    let Path((id, path)) = path.map_err(|_| ApiError::BadRequest("Invalid asset path"))?;
    Ok(content(
        state
            .services
            .themes
            .get_theme_asset(id, &format!("assets/{path}"))
            .await?,
    ))
}

fn upload_error(error: multer::Error) -> ApiError {
    match error {
        multer::Error::FieldSizeExceeded { .. } | multer::Error::StreamSizeExceeded { .. } => {
            ApiError::PayloadTooLarge
        }
        _ => ApiError::BadRequest("Expected one .vpt file in the theme field"),
    }
}

async fn read_upload(request: Request) -> Result<(String, axum::body::Bytes), ApiError> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let boundary = multer::parse_boundary(content_type).map_err(upload_error)?;
    let limits = SizeLimit::new()
        .whole_stream(MAX_PACKAGE_BYTES + 65536)
        .per_field(MAX_PACKAGE_BYTES);
    let mut fields = Multipart::with_constraints(
        request.into_body().into_data_stream(),
        boundary,
        Constraints::new()
            .allowed_fields(vec!["theme"])
            .size_limit(limits),
    );
    let field = fields
        .next_field()
        .await
        .map_err(upload_error)?
        .ok_or(ApiError::BadRequest("Theme file is required"))?;
    let filename = field.file_name().unwrap_or_default().to_owned();
    if filename.len() > 255
        || filename.contains(['/', '\\'])
        || filename.chars().any(char::is_control)
        || !filename.to_ascii_lowercase().ends_with(".vpt")
    {
        return Err(ApiError::BadRequest("Choose a .vpt file"));
    }
    let bytes = field.bytes().await.map_err(upload_error)?;
    if fields.next_field().await.map_err(upload_error)?.is_some() {
        return Err(ApiError::BadRequest("Import one theme at a time"));
    }
    Ok((filename, bytes))
}

async fn checked_upload(request: Request) -> Result<(String, axum::body::Bytes, Theme), ApiError> {
    let slot = IMPORTS.try_acquire().map_err(|_| ApiError::Unavailable)?;
    let (filename, package) = timeout(Duration::from_secs(60), read_upload(request))
        .await
        .map_err(|_| ApiError::BadRequest("Theme upload timed out"))??;

    // Keep decompression and image decoding off the async executor.
    let (theme, package, _slot) =
        tokio::task::spawn_blocking(move || (Theme::read(&package), package, slot))
            .await
            .map_err(|_| ApiError::Internal)?;
    let theme = theme.map_err(|error| ApiError::Theme(error.to_string()))?;
    Ok((filename, package, theme))
}

fn content(asset: ThemeAsset) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, asset.mime)], asset.content)
}

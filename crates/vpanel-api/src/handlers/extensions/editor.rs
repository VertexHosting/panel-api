use super::{Package, UPLOADS, Viewer, limit, upload};
use crate::{
    extractors::path::SnowflakePath,
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::extensions::package::{MANIFEST_LIMIT, MAX_BYTES, MAX_ENTRIES, Manifest},
    state::AppState,
};
use axum::{
    body::Bytes,
    extract::{Request, State},
    http::header,
    response::IntoResponse,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use multer::{Constraints, Multipart, SizeLimit};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use tokio::time::timeout;

#[derive(Serialize)]
pub struct ExtensionDocument {
    manifest: Manifest,
    files: BTreeMap<String, String>,
    revision: Option<String>,
    enabled: bool,
}

pub async fn open_extension_editor(
    user: Viewer,
    request: Request,
) -> Result<ApiResponse<ExtensionDocument>, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let (package, _) = upload(request).await?;
    Ok(ApiResponse::ok(document(package, None, false)))
}

pub async fn edit_stored_extension(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<ExtensionDocument>, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let permit = UPLOADS.try_acquire().map_err(|_| ApiError::Unavailable)?;
    let source = state.services.extensions.get_extension_source(id).await?;
    let draft = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let package = Package::read(&source.package)?;
        Ok::<_, ApiError>(document(package, Some(source.revision), source.enabled))
    })
    .await
    .map_err(|_| ApiError::Internal)??;
    Ok(ApiResponse::ok(draft))
}

pub async fn build_extension(
    user: Viewer,
    request: Request,
) -> Result<impl IntoResponse, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let permit = UPLOADS.try_acquire().map_err(|_| ApiError::Unavailable)?;
    let files = timeout(Duration::from_secs(60), read_files(request))
        .await
        .map_err(|_| ApiError::BadRequest("Extension build timed out"))??;
    let archive = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        Package::build(files)
    })
    .await
    .map_err(|_| ApiError::Internal)??;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"extension.vpx\"",
            ),
        ],
        archive,
    ))
}

pub async fn preview_extension_draft(
    State(state): State<AppState>,
    user: Viewer,
    request: Request,
) -> Result<ApiResponse<Value>, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    limit(&state, &user.actor).await?;
    let (package, _) = upload(request).await?;
    let base = state
        .services
        .extensions
        .preview_extension_draft(&user.actor.principal, &package)
        .await?;
    Ok(ApiResponse::ok(json!({"base_url": base})))
}

fn document(package: Package, revision: Option<String>, enabled: bool) -> ExtensionDocument {
    let files = package
        .files
        .into_iter()
        .map(|(path, bytes)| (path, STANDARD.encode(bytes)))
        .collect();
    ExtensionDocument {
        manifest: package.manifest,
        files,
        revision,
        enabled,
    }
}

fn field_error(error: multer::Error) -> ApiError {
    match error {
        multer::Error::FieldSizeExceeded { .. } | multer::Error::StreamSizeExceeded { .. } => {
            ApiError::PayloadTooLarge
        }
        _ => ApiError::BadRequest("Expected extension files as multipart form data"),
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
        .whole_stream((MAX_BYTES + 512 * 1024) as u64)
        .per_field(MAX_BYTES as u64)
        .for_field("manifest.json", MANIFEST_LIMIT as u64);
    let mut fields = Multipart::with_constraints(
        request.into_body().into_data_stream(),
        boundary,
        Constraints::new().size_limit(sizes),
    );
    let mut files = BTreeMap::new();
    let mut remaining = MAX_BYTES;
    while let Some(field) = fields.next_field().await.map_err(field_error)? {
        let path = field.name().unwrap_or_default().to_owned();
        if path.is_empty() || path.len() > 512 || path.ends_with('/') || files.contains_key(&path) {
            return Err(ApiError::BadRequest(
                "Invalid or duplicate extension file path",
            ));
        }
        if files.len() >= MAX_ENTRIES {
            return Err(ApiError::BadRequest(
                "Use at most 512 files including manifest.json",
            ));
        }
        let bytes = field.bytes().await.map_err(field_error)?;
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or(ApiError::PayloadTooLarge)?;
        files.insert(path, bytes);
    }
    Ok(files)
}

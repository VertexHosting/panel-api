use super::{
    Viewer,
    upload::{SLOTS, content_type, multipart_error, open_local},
};
use crate::{
    extractors::path::SnowflakePath,
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::blueprints::BlueprintService,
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
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
    time::Duration,
};
use tokio::time::timeout;
use vertex_blueprint::{Limits, MANIFEST_PATH};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[derive(Serialize)]
pub struct BlueprintDocument {
    filename: String,
    sha256: Option<String>,
    manifest: String,
    files: BTreeMap<String, String>,
}

pub async fn open_blueprint_editor(
    viewer: Viewer,
    request: Request,
) -> Result<ApiResponse<BlueprintDocument>, ApiError> {
    viewer.actor.require(Permission::BlueprintsUpload)?;
    let document = open_local(request, |filename, archive| {
        unpack(filename, None, &archive)
    })
    .await?;
    Ok(ApiResponse::ok(document))
}

pub async fn edit_stored_blueprint(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<BlueprintDocument>, ApiError> {
    viewer.actor.require(Permission::BlueprintsUpload)?;
    viewer.actor.require(Permission::BlueprintsDownload)?;
    let slot = SLOTS.try_acquire().map_err(|_| ApiError::RateLimited)?;
    let file = state.services.blueprints.get_blueprint_file(id).await?;
    let document = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        unpack(file.filename, Some(file.sha256), &file.package)
    })
    .await
    .map_err(|_| ApiError::Internal)??;
    Ok(ApiResponse::ok(document))
}

pub async fn build_blueprint(
    viewer: Viewer,
    request: Request,
) -> Result<impl IntoResponse, ApiError> {
    viewer.actor.require(Permission::BlueprintsUpload)?;
    let slot = SLOTS.try_acquire().map_err(|_| ApiError::RateLimited)?;
    let files = timeout(Duration::from_secs(120), read_files(request))
        .await
        .map_err(|_| ApiError::BadRequest("Blueprint upload timed out"))??;
    let archive = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        pack(files)
    })
    .await
    .map_err(|_| ApiError::Internal)??;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"blueprint.vbp\"",
            ),
        ],
        archive,
    ))
}

fn unpack(
    filename: String,
    sha256: Option<String>,
    archive: &[u8],
) -> Result<BlueprintDocument, ApiError> {
    let source = BlueprintService::read_package(archive)?;
    let mut files = BTreeMap::new();
    for (path, _) in source.entries() {
        if path != MANIFEST_PATH {
            let bytes = source.file(path).ok_or(ApiError::Internal)?;
            files.insert(path.to_owned(), STANDARD.encode(bytes));
        }
    }

    // Keep the original text so raw edits preserve TOML comments and formatting.
    let bytes = source.file(MANIFEST_PATH).ok_or(ApiError::Internal)?;
    let manifest = std::str::from_utf8(bytes)
        .map_err(|_| ApiError::Internal)?
        .to_owned();
    Ok(BlueprintDocument {
        filename,
        sha256,
        manifest,
        files,
    })
}

async fn read_files(request: Request) -> Result<BTreeMap<String, Bytes>, ApiError> {
    let limits = Limits::default();
    let boundary = multer::parse_boundary(content_type(&request)).map_err(multipart_error)?;
    let sizes = SizeLimit::new()
        .whole_stream(limits.total_bytes as u64 + 1024 * 1024)
        .per_field(limits.file_bytes as u64)
        .for_field(MANIFEST_PATH, limits.manifest_bytes as u64);
    let mut fields = Multipart::with_constraints(
        request.into_body().into_data_stream(),
        boundary,
        Constraints::new().size_limit(sizes),
    );
    let mut files = BTreeMap::new();
    let mut total = 0;
    while let Some(field) = fields.next_field().await.map_err(multipart_error)? {
        let path = field
            .name()
            .ok_or(ApiError::BadRequest("Missing package path"))?
            .to_owned();
        if path.is_empty() || path.len() > 240 || files.contains_key(&path) {
            return Err(ApiError::BadRequest("Invalid or duplicate package path"));
        }
        let bytes = field.bytes().await.map_err(multipart_error)?;
        total += bytes.len();
        if files.len() >= limits.entries || total > limits.total_bytes {
            return Err(ApiError::PayloadTooLarge);
        }
        files.insert(path, bytes);
    }
    if !files.contains_key(MANIFEST_PATH) {
        return Err(ApiError::BadRequest("Missing Blueprint.toml"));
    }
    Ok(files)
}

fn pack(files: BTreeMap<String, Bytes>) -> Result<Vec<u8>, ApiError> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, bytes) in files {
        writer
            .start_file(path, options)
            .map_err(|_| ApiError::BadRequest("Invalid package path"))?;
        writer.write_all(&bytes).map_err(|_| ApiError::Internal)?;
    }
    let archive = writer
        .finish()
        .map_err(|_| ApiError::Internal)?
        .into_inner();

    // Reopen the exact bytes with the same path, manifest and reference checks as an upload.
    BlueprintService::read_package(&archive)?;
    Ok(archive)
}

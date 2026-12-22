use crate::{
    extractors::permissions::Member,
    permissions::Permission::{
        AdminAccess, BlueprintsUse, BlueprintsView, InstancesReinstall, InstancesView,
    },
    response::{ApiError, ApiResponse},
    services::{
        access::Actor,
        blueprints::{BlueprintService, MAX_PACKAGE_BYTES},
        instances::{
            CreateInstanceInput,
            menus::{DefaultMenus, MenuImport, MenuReplacement},
        },
    },
};
use axum::{body::Bytes, extract::Request, http::header::CONTENT_TYPE};
use multer::{Constraints, Multipart, SizeLimit};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use tokio::{sync::Semaphore, time::timeout};
use vertex_blueprint::{Blueprint, Limits};

// Bound simultaneous uploads, database reads and ZIP expansion together.
pub(crate) static SLOTS: Semaphore = Semaphore::const_new(4);

type Variables = BTreeMap<String, String>;

struct Upload {
    filename: String,
    archive: Bytes,
    variables: Variables,
    instance: Option<CreateInstanceInput>,
    replacement: Option<MenuReplacement>,
}

enum Mode<'a> {
    Inspect,
    Save,
    Install(&'a Actor, &'a BlueprintService),
}

pub fn is_upload(request: &Request) -> bool {
    content_type(request)
        .split(';')
        .next()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("multipart/form-data"))
}

pub(crate) fn content_type(request: &Request) -> &str {
    request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

pub(crate) fn multipart_error(error: multer::Error) -> ApiError {
    match error {
        multer::Error::FieldSizeExceeded { .. } | multer::Error::StreamSizeExceeded { .. } => {
            ApiError::PayloadTooLarge
        }
        _ => ApiError::BadRequest("Invalid blueprint upload"),
    }
}

pub async fn inspect_blueprint(
    Member(actor): Member,
    request: Request,
) -> Result<ApiResponse<Value>, ApiError> {
    actor.require(InstancesView)?;
    actor.require(InstancesReinstall)?;
    inspect_upload(request).await
}

pub(crate) async fn inspect_upload(request: Request) -> Result<ApiResponse<Value>, ApiError> {
    process(request, Mode::Inspect, |upload| {
        Ok(ApiResponse::ok(BlueprintService::inspect_package(
            &upload.archive,
        )?))
    })
    .await
}

pub(crate) async fn open_local<T: Send + 'static>(
    request: Request,
    decode: impl FnOnce(String, Bytes) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    process(request, Mode::Inspect, |upload| {
        decode(upload.filename, upload.archive)
    })
    .await
}

pub(crate) async fn read_blueprint_upload(
    request: Request,
) -> Result<(Blueprint, String, Bytes), ApiError> {
    process(request, Mode::Save, |upload| {
        let info = BlueprintService::package_metadata(&upload.archive)?;
        Ok((info, upload.filename, upload.archive))
    })
    .await
}

pub(crate) async fn preview_stored_blueprint(
    library: &BlueprintService,
    id: i64,
) -> Result<Value, ApiError> {
    let slot = SLOTS.try_acquire().map_err(|_| ApiError::RateLimited)?;
    let file = library.get_blueprint_file(id).await?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let mut preview = BlueprintService::inspect_package(&file.package)?;
        preview["sha256"] = Value::String(file.sha256);
        Ok(preview)
    })
    .await
    .map_err(|_| ApiError::Internal)?
}

pub async fn read_instance_blueprint(
    request: Request,
    actor: &Actor,
    library: &BlueprintService,
) -> Result<CreateInstanceInput, ApiError> {
    process(request, Mode::Install(actor, library), |upload| {
        if upload.replacement.is_some() {
            return Err(ApiError::BadRequest(
                "Menu replacement only applies to existing instances",
            ));
        }
        let mut instance = upload
            .instance
            .ok_or(ApiError::BadRequest("Missing instance settings"))?;
        if instance.provisioning.is_some() {
            return Err(ApiError::BadRequest(
                "Choose a blueprint or resolved instructions",
            ));
        }
        let package = BlueprintService::read_package(&upload.archive)?;
        instance.provisioning = Some(BlueprintService::resolve_package(
            &package,
            upload.variables,
        )?);
        instance.menus = DefaultMenus::read(&package)?;
        Ok(instance)
    })
    .await
}

pub async fn read_reinstall_blueprint(
    request: Request,
    actor: &Actor,
    library: &BlueprintService,
) -> Result<(Value, Option<MenuImport>), ApiError> {
    process(request, Mode::Install(actor, library), |upload| {
        if upload.instance.is_some() {
            return Err(ApiError::BadRequest(
                "Reinstall keeps the existing instance settings",
            ));
        }
        let package = BlueprintService::read_package(&upload.archive)?;
        let provisioning = BlueprintService::resolve_package(&package, upload.variables)?;
        let menus = match upload.replacement {
            Some(replacement) => Some(MenuImport {
                menus: DefaultMenus::read(&package)?,
                replacement,
            }),
            None => None,
        };
        Ok((provisioning, menus))
    })
    .await
}

pub(crate) async fn menu_import(
    request: Request,
    actor: &Actor,
    library: &BlueprintService,
) -> Result<MenuImport, ApiError> {
    process(request, Mode::Install(actor, library), |upload| {
        if upload.instance.is_some() || !upload.variables.is_empty() {
            return Err(ApiError::BadRequest(
                "Menu import only accepts a blueprint and confirmation",
            ));
        }
        let replacement = upload
            .replacement
            .ok_or(ApiError::BadRequest("Review the menus before importing"))?;
        let package = BlueprintService::read_package(&upload.archive)?;
        Ok(MenuImport {
            menus: DefaultMenus::read(&package)?,
            replacement,
        })
    })
    .await
}

async fn read(request: Request, mode: Mode<'_>) -> Result<Upload, ApiError> {
    let boundary = multer::parse_boundary(content_type(&request)).map_err(multipart_error)?;
    let limit = if matches!(mode, Mode::Save) {
        MAX_PACKAGE_BYTES
    } else {
        Limits::default().archive_bytes
    };
    let sizes = SizeLimit::new()
        .whole_stream(limit + 4 * 1024 * 1024)
        .per_field(128 * 1024)
        .for_field("blueprint", limit)
        .for_field("blueprint_id", 20)
        .for_field("blueprint_sha256", 64)
        .for_field("variables", 3 * 1024 * 1024);
    let mut fields = Multipart::with_constraints(
        request.into_body().into_data_stream(),
        boundary,
        Constraints::new().size_limit(sizes),
    );
    let mut archive = None;
    let mut saved = None;
    let mut checksum = None;
    let mut instance = None;
    let mut variables = None;
    let mut replacement = None;
    while let Some(field) = fields.next_field().await.map_err(multipart_error)? {
        match field.name() {
            Some("blueprint") if archive.is_none() && saved.is_none() => {
                let name = field.file_name().unwrap_or_default();
                if !name.to_ascii_lowercase().ends_with(".vbp") {
                    return Err(ApiError::BadRequest("Choose a .vbp file"));
                }
                if matches!(mode, Mode::Save)
                    && (name.len() > 255
                        || name.contains(['/', '\\'])
                        || name.chars().any(char::is_control))
                {
                    return Err(ApiError::BadRequest("Invalid blueprint filename"));
                }
                archive = Some((
                    name.to_owned(),
                    field.bytes().await.map_err(multipart_error)?,
                ));
            }
            Some("blueprint_id") if archive.is_none() && saved.is_none() => {
                let Mode::Install(actor, library) = mode else {
                    return Err(ApiError::BadRequest("Upload a .vbp file"));
                };
                actor.require(AdminAccess)?;
                actor.require(BlueprintsView)?;
                actor.require(BlueprintsUse)?;
                let id = field
                    .text()
                    .await
                    .map_err(multipart_error)?
                    .parse::<i64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or(ApiError::BadRequest("Invalid blueprint ID"))?;
                saved = Some((library, id));
            }
            Some("blueprint_sha256") if matches!(mode, Mode::Install(..)) && checksum.is_none() => {
                checksum = Some(field.text().await.map_err(multipart_error)?);
            }
            Some("replace_menus") if matches!(mode, Mode::Install(..)) && replacement.is_none() => {
                let bytes = field.bytes().await.map_err(multipart_error)?;
                replacement =
                    Some(serde_json::from_slice(&bytes).map_err(|_| {
                        ApiError::BadRequest("Invalid menu replacement confirmation")
                    })?);
            }
            Some("variables") if matches!(mode, Mode::Install(..)) && variables.is_none() => {
                let bytes = field.bytes().await.map_err(multipart_error)?;
                variables = Some(serde_json::from_slice(&bytes).map_err(|_| {
                    ApiError::BadRequest("Expected blueprint variables as a JSON object of strings")
                })?);
            }
            Some("instance") if matches!(mode, Mode::Install(..)) && instance.is_none() => {
                let bytes = field.bytes().await.map_err(multipart_error)?;
                instance = Some(
                    serde_json::from_slice(&bytes)
                        .map_err(|_| ApiError::BadRequest("Invalid instance settings"))?,
                );
            }
            _ => return Err(ApiError::BadRequest("Unexpected or duplicate upload field")),
        }
    }

    let (filename, archive) = if let Some((library, id)) = saved {
        let file = library.get_blueprint_file(id).await?;
        if checksum.is_some_and(|expected| expected != file.sha256) {
            return Err(ApiError::Conflict(
                "This package changed. Select it again to review the new settings.",
            ));
        }
        (file.filename, Bytes::from(file.package))
    } else if checksum.is_some() {
        return Err(ApiError::BadRequest(
            "A package checksum requires a saved blueprint",
        ));
    } else {
        archive.ok_or(ApiError::BadRequest("Missing blueprint file"))?
    };
    Ok(Upload {
        filename,
        archive,
        variables: variables.unwrap_or_default(),
        replacement,
        instance,
    })
}

async fn process<T: Send + 'static>(
    request: Request,
    mode: Mode<'_>,
    operation: impl FnOnce(Upload) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let slot = SLOTS.try_acquire().map_err(|_| ApiError::RateLimited)?;
    let upload = timeout(Duration::from_secs(120), read(request, mode))
        .await
        .map_err(|_| ApiError::BadRequest("Blueprint upload timed out"))??;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        operation(upload)
    })
    .await
    .map_err(|_| ApiError::Internal)?
}

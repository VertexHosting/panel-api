pub mod editor;

use crate::{
    db::extensions::ExtensionSummary,
    extractors::{
        json::Json,
        path::SnowflakePath,
        permissions::{Member, Require},
    },
    permissions::Permission,
    response::{ApiError, ApiResponse},
    security::secret::SecretString,
    services::{
        access::Actor,
        extensions::{
            ExtensionEdit, ExtensionSettings, SavedExtension,
            hosting::{ExtensionHost, UpdateExtensionHostInput},
            package::{MAX_BYTES, Package, mime},
            runtime::{ExtensionIdentity, ExtensionTicketKind, LaunchExtensionInput},
        },
    },
    state::AppState,
};
use axum::{
    body::{Bytes, to_bytes},
    extract::{Path, Request, State},
    http::{HeaderMap, header},
    response::IntoResponse,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{sync::Semaphore, time::timeout};

static UPLOADS: Semaphore = Semaphore::const_new(2);

type Viewer = Require<{ Permission::ExtensionsView as u16 }>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeExtensionTicketRequest {
    code: SecretString,
}

pub async fn list_extensions(
    State(state): State<AppState>,
    viewer: Viewer,
) -> Result<ApiResponse<Vec<ExtensionSummary>>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .list_extensions(&viewer.actor)
            .await?,
    ))
}

pub async fn get_extension_host(
    State(state): State<AppState>,
    _: Viewer,
) -> Result<ApiResponse<ExtensionHost>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.extensions.get_extension_host().await?,
    ))
}

pub async fn update_extension_host(
    State(state): State<AppState>,
    user: Viewer,
    headers: HeaderMap,
    Json(input): Json<UpdateExtensionHostInput>,
) -> Result<ApiResponse<ExtensionHost>, ApiError> {
    user.actor.require(Permission::ExtensionsHost)?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .update_extension_host(&user.actor.principal, expected(&headers)?, input)
            .await?,
    ))
}

pub async fn install_extension(
    State(state): State<AppState>,
    user: Viewer,
    request: Request,
) -> Result<ApiResponse<SavedExtension>, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let (package, bytes) = upload(request).await?;
    Ok(ApiResponse::created(
        state
            .services
            .extensions
            .install_extension(&user.actor.principal, &package, &bytes)
            .await?,
    ))
}

pub async fn replace_extension(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<SavedExtension>, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let revision = expected(request.headers())?;
    let (package, bytes) = upload(request).await?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .edit_extension(
                &user.actor.principal,
                id,
                revision,
                ExtensionEdit::Replace(&package, &bytes),
            )
            .await?,
    ))
}

pub async fn download_extension(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let data = state.services.extensions.download_extension(id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"extension.vpx\"",
            ),
        ],
        data,
    ))
}

pub async fn configure_extension(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    headers: HeaderMap,
    Json(settings): Json<ExtensionSettings>,
) -> Result<ApiResponse<SavedExtension>, ApiError> {
    user.actor.require(Permission::ExtensionsManage)?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .edit_extension(
                &user.actor.principal,
                id,
                expected(&headers)?,
                ExtensionEdit::Configure(settings),
            )
            .await?,
    ))
}

pub async fn rotate_extension_secret(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    headers: HeaderMap,
) -> Result<ApiResponse<SavedExtension>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .edit_extension(
                &user.actor.principal,
                id,
                expected(&headers)?,
                ExtensionEdit::RotateSecret,
            )
            .await?,
    ))
}

pub async fn delete_extension(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    headers: HeaderMap,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .extensions
        .edit_extension(
            &user.actor.principal,
            id,
            expected(&headers)?,
            ExtensionEdit::Delete,
        )
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn list_available_extensions(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<Value>>, ApiError> {
    let hosting = state.services.extensions.get_extension_host().await?;
    if hosting.origin.is_none() {
        return Ok(ApiResponse::ok(Vec::new()));
    }
    hosting.require()?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .list_available_extensions(&actor.principal)
            .await?,
    ))
}

pub async fn launch_extension(
    State(state): State<AppState>,
    Member(actor): Member,
    Path(slug): Path<String>,
    Json(input): Json<LaunchExtensionInput>,
) -> Result<ApiResponse<Value>, ApiError> {
    limit(&state, &actor).await?;
    let (origin, ticket) = state
        .services
        .extensions
        .issue_extension_ticket(&actor.principal, &slug, input, ExtensionTicketKind::Frame)
        .await?;
    Ok(ApiResponse::ok(
        json!({"base_url": format!("{origin}/{ticket}/")}),
    ))
}

pub async fn authorize_extension(
    State(state): State<AppState>,
    Member(actor): Member,
    Path(slug): Path<String>,
    Json(input): Json<LaunchExtensionInput>,
) -> Result<ApiResponse<Value>, ApiError> {
    limit(&state, &actor).await?;
    let (_, code) = state
        .services
        .extensions
        .issue_extension_ticket(&actor.principal, &slug, input, ExtensionTicketKind::Code)
        .await?;
    Ok(ApiResponse::ok(json!({"code": code, "expires_in": 60})))
}

pub async fn exchange_extension_ticket(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(input): Json<ExchangeExtensionTicketRequest>,
) -> Result<ApiResponse<ExtensionIdentity>, ApiError> {
    if headers.get_all(header::AUTHORIZATION).iter().count() != 1 {
        return Err(ApiError::Unauthorized);
    }
    let secret = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(ApiError::Unauthorized)?;
    state
        .services
        .extensions
        .get_extension_host()
        .await?
        .require()?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .exchange_extension_ticket(&slug, secret, input.code.expose())
            .await?,
    ))
}

pub async fn get_extension_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((ticket, path)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let hosting = state.services.extensions.get_extension_host().await?;
    if hosting.origin.is_none() {
        return Err(ApiError::NotFound);
    }
    let (origin, panel) = hosting.require()?;
    let authority = origin.split_once("://").ok_or(ApiError::Unavailable)?.1;
    if headers.get(header::HOST).and_then(|v| v.to_str().ok()) != Some(authority) {
        return Err(ApiError::NotFound);
    }
    let content_type = mime(&path).ok_or(ApiError::NotFound)?;
    let asset = state
        .services
        .extensions
        .get_extension_asset(&ticket, &path)
        .await?;
    let base = format!("{origin}/{ticket}/");
    let backend = asset.api_url.as_deref().unwrap_or("'none'");
    let csp = format!(
        "default-src 'none'; sandbox allow-scripts; frame-ancestors {panel}; base-uri 'none'; form-action 'none'; script-src {base}; style-src {base}; img-src {base} data:; font-src {base}; connect-src {backend}"
    );
    Ok((
        [
            (header::CONTENT_TYPE, content_type.to_owned()),
            (header::CONTENT_SECURITY_POLICY, csp),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "null".to_owned()),
        ],
        asset.content,
    ))
}

fn expected(headers: &HeaderMap) -> Result<i64, ApiError> {
    headers
        .get(header::IF_MATCH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix('"')?.strip_suffix('"'))
        .and_then(|value| value.parse().ok())
        .filter(|n| *n > 0)
        .ok_or(ApiError::BadRequest(
            "Set If-Match to the quoted extension revision",
        ))
}

async fn upload(request: Request) -> Result<(Package, Bytes), ApiError> {
    let permit = UPLOADS.try_acquire().map_err(|_| ApiError::Unavailable)?;
    let bytes = timeout(
        Duration::from_secs(60),
        to_bytes(request.into_body(), MAX_BYTES),
    )
    .await
    .map_err(|_| ApiError::BadRequest("Extension upload timed out"))?
    .map_err(|_| ApiError::PayloadTooLarge)?;
    let (package, bytes) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        (Package::read(&bytes), bytes)
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    Ok((package?, bytes))
}

async fn limit(state: &AppState, actor: &Actor) -> Result<(), ApiError> {
    let id = actor.principal.session()?.user_id.to_string();
    state
        .services
        .rate_limits
        .check("extension-tickets", &id, 120, 60)
        .await?;
    Ok(())
}

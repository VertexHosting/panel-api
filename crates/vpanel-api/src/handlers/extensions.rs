pub mod editor;

use crate::{
    db::extensions::Summary,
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
            Edit, Saved, Settings,
            hosting::{Hosting, Update},
            package::{MAX_BYTES, Package, mime},
            runtime::{Identity, Launch, Ticket},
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

type Viewer = Require<{ Permission::ExtensionsView as u16 }>;
type Response<T> = Result<ApiResponse<T>, ApiError>;
static UPLOADS: Semaphore = Semaphore::const_new(2);

pub async fn list(State(state): State<AppState>, viewer: Viewer) -> Response<Vec<Summary>> {
    Ok(ApiResponse::ok(
        state.services.extensions.list(&viewer.actor).await?,
    ))
}

pub async fn host_status(State(state): State<AppState>, _: Viewer) -> Response<Hosting> {
    Ok(ApiResponse::ok(state.services.extensions.hosting().await?))
}

pub async fn update_host(
    State(state): State<AppState>,
    user: Viewer,
    headers: HeaderMap,
    Json(input): Json<Update>,
) -> Response<Hosting> {
    user.actor.require(Permission::ExtensionsHost)?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .update_host(&user.actor.principal, expected(&headers)?, input)
            .await?,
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

pub async fn install(
    State(state): State<AppState>,
    user: Viewer,
    request: Request,
) -> Response<Saved> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let (package, bytes) = upload(request).await?;
    Ok(ApiResponse::created(
        state
            .services
            .extensions
            .install(&user.actor.principal, &package, &bytes)
            .await?,
    ))
}

pub async fn replace(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Response<Saved> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let revision = expected(request.headers())?;
    let (package, bytes) = upload(request).await?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .edit(
                &user.actor.principal,
                id,
                revision,
                Edit::Replace(&package, &bytes),
            )
            .await?,
    ))
}

pub async fn download(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<impl IntoResponse, ApiError> {
    user.actor.require(Permission::ExtensionsInstall)?;
    let data = state.services.extensions.download(id).await?;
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

pub async fn configure(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    headers: HeaderMap,
    Json(settings): Json<Settings>,
) -> Response<Saved> {
    user.actor.require(Permission::ExtensionsManage)?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .edit(
                &user.actor.principal,
                id,
                expected(&headers)?,
                Edit::Configure(settings),
            )
            .await?,
    ))
}

pub async fn rotate(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    headers: HeaderMap,
) -> Response<Saved> {
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .edit(
                &user.actor.principal,
                id,
                expected(&headers)?,
                Edit::RotateSecret,
            )
            .await?,
    ))
}

pub async fn delete(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    headers: HeaderMap,
) -> Response<()> {
    state
        .services
        .extensions
        .edit(&user.actor.principal, id, expected(&headers)?, Edit::Delete)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn registry(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Response<Vec<Value>> {
    let hosting = state.services.extensions.hosting().await?;
    if hosting.origin.is_none() {
        return Ok(ApiResponse::ok(Vec::new()));
    }
    hosting.require()?;
    Ok(ApiResponse::ok(
        state.services.extensions.registry(&actor.principal).await?,
    ))
}

async fn limit(state: &AppState, actor: &Actor) -> Result<(), ApiError> {
    let id = actor.principal.session()?.user_id.to_string();
    state
        .services
        .limits
        .check("extension-tickets", &id, 120, 60)
        .await?;
    Ok(())
}

pub async fn launch(
    State(state): State<AppState>,
    Member(actor): Member,
    Path(slug): Path<String>,
    Json(input): Json<Launch>,
) -> Response<Value> {
    limit(&state, &actor).await?;
    let (origin, ticket) = state
        .services
        .extensions
        .issue(&actor.principal, &slug, input, Ticket::Frame)
        .await?;
    Ok(ApiResponse::ok(
        json!({"base_url": format!("{origin}/{ticket}/")}),
    ))
}

pub async fn authorize(
    State(state): State<AppState>,
    Member(actor): Member,
    Path(slug): Path<String>,
    Json(input): Json<Launch>,
) -> Response<Value> {
    limit(&state, &actor).await?;
    let (_, code) = state
        .services
        .extensions
        .issue(&actor.principal, &slug, input, Ticket::Code)
        .await?;
    Ok(ApiResponse::ok(json!({"code": code, "expires_in": 60})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    code: SecretString,
}

pub async fn exchange(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(input): Json<Exchange>,
) -> Response<Identity> {
    if headers.get_all(header::AUTHORIZATION).iter().count() != 1 {
        return Err(ApiError::Unauthorized);
    }
    let secret = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(ApiError::Unauthorized)?;
    state.services.extensions.hosting().await?.require()?;
    Ok(ApiResponse::ok(
        state
            .services
            .extensions
            .exchange(&slug, secret, input.code.expose())
            .await?,
    ))
}

pub async fn asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((ticket, path)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let hosting = state.services.extensions.hosting().await?;
    if hosting.origin.is_none() {
        return Err(ApiError::NotFound);
    }
    let (origin, panel) = hosting.require()?;
    let authority = origin.split_once("://").ok_or(ApiError::Unavailable)?.1;
    if headers.get(header::HOST).and_then(|v| v.to_str().ok()) != Some(authority) {
        return Err(ApiError::NotFound);
    }
    let content_type = mime(&path).ok_or(ApiError::NotFound)?;
    let asset = state.services.extensions.asset(&ticket, &path).await?;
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

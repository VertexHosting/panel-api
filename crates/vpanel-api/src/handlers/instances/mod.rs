pub(crate) mod blueprint;
pub(crate) mod imports;
pub(crate) mod menus;

use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnodes::instances::{
        Assignment, Create, Filter, Import, Page, Registration, Scope, Summary, favorite,
        preferences::{Preference, Primary, Rename},
        sockets,
    },
    state::AppState,
};
use axum::{
    Extension,
    extract::{FromRequest, FromRequestParts, Path, Query, Request, State, WebSocketUpgrade},
    http::Method,
    response::{IntoResponse, Response},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenameInstance {
    name: String,
}

pub async fn rename(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<RenameInstance>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .rename_instance(&actor, scope, id, &input.name)
        .await?;

    Ok(ApiResponse::ok(()))
}

pub async fn primary_application(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Primary>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .set_preference(&actor, scope, id, Preference::Application(input))
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn rename_allocation(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Rename>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .set_preference(&actor, Scope::Admin, id, Preference::Allocation(input))
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn list(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    filter: Result<Query<Filter>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<Page>, ApiError> {
    let Query(filter) = filter.map_err(|_| ApiError::BadRequest("Invalid inventory filter"))?;
    Ok(ApiResponse::ok(
        state
            .services
            .vnodes
            .list_instances(&actor, scope, filter)
            .await?,
    ))
}

pub async fn get(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Summary>, ApiError> {
    let row = state.services.vnodes.instance(&actor, scope, id).await?;
    Ok(ApiResponse::ok(Summary::new(row, scope, &actor)?))
}

pub async fn create(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<Summary>, ApiError> {
    let input = if blueprint::is_upload(&request) {
        actor.require(Permission::InstancesView)?;
        actor.require(Permission::InstancesCreate)?;
        actor.require(Permission::VNodesView)?;
        actor.require(Permission::InstancesReinstall)?;
        blueprint::create(request, &actor, &state.services.blueprints).await?
    } else {
        Json::<Create>::from_request(request, &state).await?.0
    };

    // Finish saving the remote ID even when the browser leaves during creation.
    let task = tokio::spawn(async move {
        state
            .services
            .vnodes
            .register_instance(actor, id, Registration::New(input))
            .await
    });
    Ok(ApiResponse::accepted(
        task.await.map_err(|_| ApiError::Internal)??,
    ))
}

pub async fn import(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Import>,
) -> Result<ApiResponse<Summary>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .vnodes
            .register_instance(actor, id, Registration::Existing(input))
            .await?,
    ))
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Destination {
    Workspace {
        workspace_id: crate::types::id::Snowflake,
    },
    User {
        owner_id: String,
    },
}

pub async fn assign(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Destination>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let target = match input {
        Destination::Workspace { workspace_id } => Assignment::Workspace(workspace_id.0),
        Destination::User { owner_id } if owner_id.is_empty() => Assignment::Unassigned,
        Destination::User { owner_id } => Assignment::User(
            owner_id
                .parse::<i64>()
                .ok()
                .filter(|x| *x > 0)
                .ok_or(ApiError::BadRequest("Invalid user ID"))?,
        ),
    };
    state
        .services
        .vnodes
        .assign_instance(&actor, scope, id, target)
        .await?;
    Ok(ApiResponse::ok("Assignment updated"))
}

#[derive(Deserialize)]
pub struct Target {
    id: i64,
    #[serde(default)]
    path: String,
}

pub async fn request(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    target: Result<Path<Target>, axum::extract::rejection::PathRejection>,
    request: Request,
) -> Result<Response, ApiError> {
    let Path(Target { id, path }) =
        target.map_err(|_| ApiError::BadRequest("Invalid instance path"))?;
    let service = &state.services.vnodes;
    if request.method() == Method::GET && sockets::channel(&path).is_some() {
        let (mut parts, _) = request.into_parts();
        let query = parts.uri.query().unwrap_or_default().to_owned();
        let upgrade = WebSocketUpgrade::from_request_parts(&mut parts, &state)
            .await
            .map_err(|_| ApiError::BadRequest("WebSocket upgrade required"))?;
        return service
            .guest_socket(actor, scope, id, path, query, upgrade)
            .await;
    }
    if request.method() == Method::POST && matches!(path.as_str(), "start" | "stop" | "restart") {
        // A disconnected browser must not interrupt a restart after shutdown.
        let service = service.clone();
        return tokio::spawn(async move {
            if path == "restart" {
                service.restart(actor, scope, id, request).await
            } else {
                service
                    .guest_request(actor, scope, id, path, request, None)
                    .await
            }
        })
        .await
        .map_err(|_| ApiError::Internal)?;
    }

    if scope == Scope::Workspace && path == "blueprints/inspect" && request.method() == Method::POST
    {
        service.check_reinstall(&actor, scope, id).await?;
        return Ok(blueprint::inspect_upload(request).await?.into_response());
    }

    if path == "reinstall" && request.method() == Method::POST && blueprint::is_upload(&request) {
        service.check_reinstall(&actor, scope, id).await?;
        let (provisioning, menus) =
            blueprint::reinstall(request, &actor, &state.services.blueprints).await?;
        let body = serde_json::to_vec(&serde_json::json!({ "provisioning": provisioning }))
            .map_err(|_| ApiError::Internal)?;
        let request = Request::post("/reinstall")
            .header("content-type", "application/json")
            .body(body.into())
            .map_err(|_| ApiError::Internal)?;
        // Once sent, keep the attempt-to-menu association even if the browser leaves.
        let service = service.clone();
        return tokio::spawn(async move {
            service
                .guest_request(actor, scope, id, path, request, menus)
                .await
        })
        .await
        .map_err(|_| ApiError::Internal)?;
    }
    service
        .guest_request(actor, scope, id, path, request, None)
        .await
}

pub async fn favorite<const FAV: bool>(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(instance_id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .vnodes
        .favorite_instance(
            actor,
            favorite::Input {
                fav: FAV,
                instance_id,
            },
        )
        .await?;

    match FAV {
        true => Ok(ApiResponse::ok("Instance added to favorites")),
        false => Ok(ApiResponse::ok("Instance removed from favorites")),
    }
}

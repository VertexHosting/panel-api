pub(crate) mod menu_imports;
pub(crate) mod menus;

use super::blueprints::upload;
use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::instances::{
        Assignment, CreateInstanceInput, ImportInstanceInput, InstanceListFilter, InstancePage,
        InstanceRegistration, InstanceScope, InstanceSummary, PlacementProposal,
        preferences::{InstancePreference, RenameAllocationInput, PrimaryApplicationInput},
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
pub struct RenameInstanceRequest {
    name: String,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum AssignmentDestination {
    Workspace {
        workspace_id: crate::types::id::Snowflake,
    },
    User {
        owner_id: String,
    },
}

#[derive(Deserialize)]
pub struct InstanceTarget {
    id: i64,
    #[serde(default)]
    path: String,
}

pub async fn list_instances(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    filter: Result<Query<InstanceListFilter>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<InstancePage>, ApiError> {
    let Query(filter) = filter.map_err(|_| ApiError::BadRequest("Invalid inventory filter"))?;
    let page = state
        .services
        .instances
        .list_instances(&actor, scope, filter)
        .await?;
    Ok(ApiResponse::ok(page))
}

pub async fn get_instance(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<InstanceSummary>, ApiError> {
    let row = state
        .services
        .instances
        .get_instance(&actor, scope, id)
        .await?;
    Ok(ApiResponse::ok(InstanceSummary::new(row, scope, &actor)?))
}

pub async fn rename_instance(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<RenameInstanceRequest>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .rename_instance(&actor, scope, id, &input.name)
        .await?;

    Ok(ApiResponse::ok(()))
}

pub async fn set_primary_application<const SET: bool>(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<PrimaryApplicationInput>,
) -> Result<ApiResponse<()>, ApiError> {
    let setting = match SET {
        true => InstancePreference::SetApplication(input),
        false => InstancePreference::RemoveApplication(input),
    };

    state
        .services
        .instances
        .set_instance_preference(&actor, scope, id, setting)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn rename_allocation(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<RenameAllocationInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .set_instance_preference(
            &actor,
            InstanceScope::Admin,
            id,
            InstancePreference::Allocation(input),
        )
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn preview_instance_placement(
    State(state): State<AppState>,
    Member(actor): Member,
    Json(input): Json<CreateInstanceInput>,
) -> Result<ApiResponse<PlacementProposal>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .instances
            .preview_instance_placement(&actor, &input)
            .await?,
    ))
}

pub async fn create_instance(
    State(state): State<AppState>,
    Member(actor): Member,
    request: Request,
) -> Result<ApiResponse<InstanceSummary>, ApiError> {
    create_on(state, actor, None, request).await
}

pub async fn create_instance_on_vnode(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<InstanceSummary>, ApiError> {
    create_on(state, actor, Some(id), request).await
}

pub async fn import_instance(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<ImportInstanceInput>,
) -> Result<ApiResponse<InstanceSummary>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .instances
            .register_instance(actor, Some(id), InstanceRegistration::Existing(input))
            .await?,
    ))
}

pub async fn assign_instance(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<AssignmentDestination>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let target = match input {
        AssignmentDestination::Workspace { workspace_id } => Assignment::Workspace(workspace_id.0),
        AssignmentDestination::User { owner_id } if owner_id.is_empty() => Assignment::Unassigned,
        AssignmentDestination::User { owner_id } => Assignment::User(
            owner_id
                .parse::<i64>()
                .ok()
                .filter(|x| *x > 0)
                .ok_or(ApiError::BadRequest("Invalid user ID"))?,
        ),
    };
    state
        .services
        .instances
        .assign_instance(&actor, scope, id, target)
        .await?;
    Ok(ApiResponse::ok("Assignment updated"))
}

pub async fn forward_instance_request(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    target: Result<Path<InstanceTarget>, axum::extract::rejection::PathRejection>,
    request: Request,
) -> Result<Response, ApiError> {
    let Path(InstanceTarget { id, path }) =
        target.map_err(|_| ApiError::BadRequest("Invalid instance path"))?;
    let service = &state.services.instances;
    if request.method() == Method::GET && sockets::channel(&path).is_some() {
        let (mut parts, _) = request.into_parts();
        let query = parts.uri.query().unwrap_or_default().to_owned();
        let upgrade = WebSocketUpgrade::from_request_parts(&mut parts, &state)
            .await
            .map_err(|_| ApiError::BadRequest("WebSocket upgrade required"))?;
        return service
            .open_instance_socket(actor, scope, id, path, query, upgrade)
            .await;
    }
    if request.method() == Method::POST
        && matches!(path.as_str(), "start" | "stop" | "force-stop" | "restart")
    {
        // Finish power changes even if the browser disconnects.
        let service = service.clone();
        return tokio::spawn(async move {
            if path == "restart" {
                service.restart_instance(actor, scope, id, request).await
            } else {
                service
                    .forward_instance_request(actor, scope, id, path, request, None)
                    .await
            }
        })
        .await
        .map_err(|_| ApiError::Internal)?;
    }

    if scope == InstanceScope::Workspace
        && path == "blueprints/inspect"
        && request.method() == Method::POST
    {
        service.check_reinstall(&actor, scope, id).await?;
        return Ok(upload::inspect_upload(request).await?.into_response());
    }

    if path == "reinstall" && request.method() == Method::POST && upload::is_upload(&request) {
        service.check_reinstall(&actor, scope, id).await?;
        let (provisioning, menus) =
            upload::read_reinstall_blueprint(request, &actor, &state.services.blueprints).await?;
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
                .forward_instance_request(actor, scope, id, path, request, menus)
                .await
        })
        .await
        .map_err(|_| ApiError::Internal)?;
    }
    service
        .forward_instance_request(actor, scope, id, path, request, None)
        .await
}

pub async fn set_instance_favorite<const FAVORITE: bool>(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(instance_id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .instances
        .set_instance_favorite(&actor, instance_id, FAVORITE)
        .await?;

    match FAVORITE {
        true => Ok(ApiResponse::ok("Instance added to favorites")),
        false => Ok(ApiResponse::ok("Instance removed from favorites")),
    }
}

pub async fn set_instance_suspension<const SUSPEND: bool>(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(instance_id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let service = state.services.instances.clone();
    // Finish the shutdown even if the admin navigates away.
    tokio::spawn(async move {
        service
            .set_instance_suspension(&actor, instance_id, SUSPEND)
            .await
    })
    .await
    .map_err(|_| ApiError::Internal)??;

    Ok(ApiResponse::ok("Instance suspension updated"))
}

async fn create_on(
    state: AppState,
    actor: crate::services::access::Actor,
    id: Option<i64>,
    request: Request,
) -> Result<ApiResponse<InstanceSummary>, ApiError> {
    let input = if upload::is_upload(&request) {
        actor.require(Permission::InstancesView)?;
        actor.require(Permission::InstancesCreate)?;
        actor.require(Permission::VNodesView)?;
        actor.require(Permission::InstancesReinstall)?;
        upload::read_instance_blueprint(request, &actor, &state.services.blueprints).await?
    } else {
        Json::<CreateInstanceInput>::from_request(request, &state)
            .await?
            .0
    };

    // Finish saving the remote ID even when the browser leaves during creation.
    let task = tokio::spawn(async move {
        state
            .services
            .instances
            .register_instance(actor, id, InstanceRegistration::New(Box::new(input)))
            .await
    });
    Ok(ApiResponse::accepted(
        task.await.map_err(|_| ApiError::Internal)??,
    ))
}

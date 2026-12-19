use crate::{
    db::workspaces::members::Invitation,
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    permissions::Bitfield,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::{Path, State, rejection::PathRejection};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invite {
    identifier: String,
    permissions: Bitfield,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    permissions: Bitfield,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    allowed: Bitfield,
    denied: Bitfield,
}

type Target = Result<Path<(i64, i64)>, PathRejection>;

fn bad_path(_: PathRejection) -> ApiError {
    ApiError::BadRequest("Invalid workspace, member or instance ID")
}

pub async fn invite(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Invite>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check(
            "workspace-invite",
            &actor.principal.session()?.user_id.to_string(),
            30,
            600,
        )
        .await?;
    state
        .services
        .workspaces
        .invite(&actor.principal, id, &input.identifier, input.permissions)
        .await?;
    Ok(ApiResponse::created("Invitation sent"))
}

pub async fn inbox(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<Invitation>>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .workspaces
            .invitations(actor.principal.session()?.user_id)
            .await?,
    ))
}

pub async fn accept(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<String>, ApiError> {
    let workspace = state
        .services
        .workspaces
        .respond(&actor.principal, id, true)
        .await?;
    Ok(ApiResponse::ok(workspace.to_string()))
}

pub async fn decline(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .workspaces
        .respond(&actor.principal, id, false)
        .await?;
    Ok(ApiResponse::ok("Invitation declined"))
}

pub async fn cancel(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Target,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .remove(&actor.principal, id, user, true)
        .await?;
    Ok(ApiResponse::ok("Invitation revoked"))
}

pub async fn edit(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Target,
    Json(input): Json<Permissions>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .edit(&actor.principal, id, user, input.permissions)
        .await?;
    Ok(ApiResponse::ok("Workspace permissions updated"))
}

pub async fn remove(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Target,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .remove(&actor.principal, id, user, false)
        .await?;
    Ok(ApiResponse::ok("Membership removed"))
}

pub async fn override_guest(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Result<Path<(i64, i64, i64)>, PathRejection>,
    Json(input): Json<Override>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user, instance)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .override_guest(
            &actor.principal,
            id,
            user,
            instance,
            input.allowed,
            input.denied,
        )
        .await?;
    Ok(ApiResponse::ok("Instance permissions updated"))
}

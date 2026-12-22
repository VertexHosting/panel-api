use crate::{
    db::workspaces::{Destination, members::Invitation},
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    permissions::{Bitfield, Permission},
    response::{ApiError, ApiResponse},
    services::workspaces::{Workspace, WorkspaceDetails},
    state::AppState,
};
use axum::extract::{Path, Query, State, rejection::PathRejection};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceName {
    name: String,
}

#[derive(Deserialize)]
pub struct WorkspaceSearch {
    q: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InviteWorkspaceMemberRequest {
    identifier: String,
    permissions: Bitfield,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspacePermissions {
    permissions: Bitfield,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstancePermissionOverride {
    allowed: Bitfield,
    denied: Bitfield,
}

type Target = Result<Path<(i64, i64)>, PathRejection>;

pub async fn list_workspaces(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<Workspace>>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.workspaces.list_workspaces(&actor).await?,
    ))
}

pub async fn create_workspace(
    State(state): State<AppState>,
    Member(actor): Member,
    Json(input): Json<WorkspaceName>,
) -> Result<ApiResponse<Workspace>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .workspaces
            .create_workspace(&actor.principal, &input.name)
            .await?,
    ))
}

pub async fn get_workspace(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<WorkspaceDetails>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.workspaces.get_workspace(&actor, id).await?,
    ))
}

pub async fn search_workspaces(
    State(state): State<AppState>,
    Member(actor): Member,
    input: Result<Query<WorkspaceSearch>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<Vec<Destination>>, ApiError> {
    actor.require(Permission::InstancesView)?;
    actor.require(Permission::InstancesAssign)?;
    let Query(query) = input.map_err(|_| ApiError::BadRequest("Invalid workspace search"))?;
    Ok(ApiResponse::ok(
        state
            .services
            .workspaces
            .search_workspaces(&query.q)
            .await?,
    ))
}

pub async fn rename_workspace(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<WorkspaceName>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .workspaces
        .rename_workspace(&actor.principal, id, &input.name)
        .await?;
    Ok(ApiResponse::ok("Workspace renamed"))
}

pub async fn delete_workspace(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .workspaces
        .delete_workspace(&actor.principal, id)
        .await?;
    Ok(ApiResponse::ok("Workspace deleted"))
}

pub async fn invite_workspace_member(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<InviteWorkspaceMemberRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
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
        .invite_workspace_member(&actor.principal, id, &input.identifier, input.permissions)
        .await?;
    Ok(ApiResponse::created("Invitation sent"))
}

pub async fn list_workspace_invitations(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<Invitation>>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .workspaces
            .list_workspace_invitations(actor.principal.session()?.user_id)
            .await?,
    ))
}

pub async fn accept_workspace_invitation(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<String>, ApiError> {
    let workspace = state
        .services
        .workspaces
        .respond_to_workspace_invitation(&actor.principal, id, true)
        .await?;
    Ok(ApiResponse::ok(workspace.to_string()))
}

pub async fn decline_workspace_invitation(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .workspaces
        .respond_to_workspace_invitation(&actor.principal, id, false)
        .await?;
    Ok(ApiResponse::ok("Invitation declined"))
}

pub async fn cancel_workspace_invitation(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Target,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .remove_workspace_member(&actor.principal, id, user, true)
        .await?;
    Ok(ApiResponse::ok("Invitation revoked"))
}

pub async fn update_workspace_member(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Target,
    Json(input): Json<WorkspacePermissions>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .update_workspace_member(&actor.principal, id, user, input.permissions)
        .await?;
    Ok(ApiResponse::ok("Workspace permissions updated"))
}

pub async fn remove_workspace_member(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Target,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .remove_workspace_member(&actor.principal, id, user, false)
        .await?;
    Ok(ApiResponse::ok("Membership removed"))
}

pub async fn update_instance_permissions(
    State(state): State<AppState>,
    Member(actor): Member,
    path: Result<Path<(i64, i64, i64)>, PathRejection>,
    Json(input): Json<InstancePermissionOverride>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    let Path((id, user, instance)) = path.map_err(bad_path)?;
    state
        .services
        .workspaces
        .update_instance_permissions(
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

fn bad_path(_: PathRejection) -> ApiError {
    ApiError::BadRequest("Invalid workspace, member or instance ID")
}

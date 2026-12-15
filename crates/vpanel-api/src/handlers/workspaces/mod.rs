mod membership;
pub use membership::{accept, cancel, decline, edit, inbox, invite, override_guest, remove};

use crate::{
    db::workspaces::Destination,
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::workspaces::{Details, Workspace},
    state::AppState,
};
use axum::extract::{Query, State};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Name {
    name: String,
}

#[derive(Deserialize)]
pub struct Search {
    q: String,
}

pub async fn list(
    State(state): State<AppState>,
    Member(actor): Member,
) -> Result<ApiResponse<Vec<Workspace>>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .workspaces
            .list(actor.principal.user_id)
            .await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    Member(actor): Member,
    Json(input): Json<Name>,
) -> Result<ApiResponse<Workspace>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .workspaces
            .create(&actor.principal, &input.name)
            .await?,
    ))
}

pub async fn details(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Details>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .workspaces
            .details(actor.principal.user_id, id)
            .await?,
    ))
}

pub async fn lookup(
    State(state): State<AppState>,
    Member(actor): Member,
    input: Result<Query<Search>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<Vec<Destination>>, ApiError> {
    actor.require(Permission::InstancesView)?;
    actor.require(Permission::InstancesAssign)?;
    let Query(query) = input.map_err(|_| ApiError::BadRequest("Invalid workspace search"))?;
    Ok(ApiResponse::ok(
        state.services.workspaces.lookup(&query.q).await?,
    ))
}

pub async fn rename(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Name>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .workspaces
        .rename(&actor.principal, id, &input.name)
        .await?;
    Ok(ApiResponse::ok("Workspace renamed"))
}

pub async fn delete(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .workspaces
        .delete(&actor.principal, id)
        .await?;
    Ok(ApiResponse::ok("Workspace deleted"))
}

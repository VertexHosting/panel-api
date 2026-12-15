use super::Output;
use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    security::secret::SecretString,
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredentialsInput {
    api_token: SecretString,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EndpointInput {
    endpoint: String,
    api_token: SecretString,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaintenanceInput {
    maintenance_mode: bool,
}

pub async fn rotate(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesRotateCredentials as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<CredentialsInput>,
) -> Result<ApiResponse<Output>, ApiError> {
    let node = state
        .services
        .vnodes
        .rotate_credentials(&access.actor.principal, id, input.api_token)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn rewrap(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesRotateCredentials as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Output>, ApiError> {
    let node = state
        .services
        .vnodes
        .rewrap_credentials(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn change_endpoint(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdateEndpoint as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<EndpointInput>,
) -> Result<ApiResponse<Output>, ApiError> {
    access.actor.require(Permission::VNodesRotateCredentials)?;
    let node = state
        .services
        .vnodes
        .change_endpoint(&access.actor.principal, id, input.endpoint, input.api_token)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn maintenance(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesSetMaintenance as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<MaintenanceInput>,
) -> Result<ApiResponse<Output>, ApiError> {
    let node = state
        .services
        .vnodes
        .set_maintenance(&access.actor.principal, id, input.maintenance_mode)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

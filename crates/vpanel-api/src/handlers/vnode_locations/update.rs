use super::Output;
use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnode_locations::update,
    state::AppState,
};
use axum::extract::State;

pub async fn update(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsUpdate as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<update::Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let location = state
        .services
        .vnode_locations
        .update(&access.actor.principal, id, input)
        .await?;

    Ok(ApiResponse::ok(location.into()))
}

pub async fn delete(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsDelete as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .vnode_locations
        .delete(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok("vNode location deleted"))
}

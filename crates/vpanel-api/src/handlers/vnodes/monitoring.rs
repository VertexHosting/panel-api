use crate::{
    extractors::{path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnodes::{
        metrics::{Bridge, GuestSample, Pools},
        monitoring::{Health, Report},
    },
    state::AppState,
};
use axum::extract::State;

pub async fn health(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesHealth as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Health>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.health(id).await?;

    Ok(ApiResponse::ok(data))
}

pub async fn report(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesReport as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Report>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.report(id).await?;

    Ok(ApiResponse::ok(data))
}

pub async fn guests(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesGuestStats as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<GuestSample>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let include_registrations = access.actor.require(Permission::InstancesView).is_ok();
    let data = state
        .services
        .vnodes
        .guests(id, include_registrations)
        .await?;

    Ok(ApiResponse::ok(data))
}

pub async fn pools(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Pools>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.pools(id).await?;

    Ok(ApiResponse::ok(data))
}

pub async fn bridges(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<Bridge>>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.bridges(id).await?;

    Ok(ApiResponse::ok(data))
}

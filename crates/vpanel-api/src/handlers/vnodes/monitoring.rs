use crate::{
    extractors::{path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnodes::{
        metrics::{Bridge, GuestSample, Pools},
        monitoring::{VNodeHealth, VNodeReport},
    },
    state::AppState,
};
use axum::extract::State;

pub async fn get_vnode_health(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesHealth as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<VNodeHealth>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.get_vnode_health(id).await?;

    Ok(ApiResponse::ok(data))
}

pub async fn get_vnode_report(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesReport as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<VNodeReport>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.get_vnode_report(id).await?;

    Ok(ApiResponse::ok(data))
}

pub async fn get_instance_stats(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesGuestStats as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<GuestSample>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let include_registrations = access.actor.require(Permission::InstancesView).is_ok();
    let data = state
        .services
        .vnodes
        .get_instance_stats(id, include_registrations)
        .await?;

    Ok(ApiResponse::ok(data))
}

pub async fn get_network_capacity(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Pools>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.get_network_capacity(id).await?;

    Ok(ApiResponse::ok(data))
}

pub async fn list_networks(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<Bridge>>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let data = state.services.vnodes.list_networks(id).await?;

    Ok(ApiResponse::ok(data))
}

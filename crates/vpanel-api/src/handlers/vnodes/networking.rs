use crate::services::vnodes::metrics::{AddressPool, PortPool};
use crate::{
    db::vnodes::aliases::Aliases,
    extractors::{
        json::Json,
        pagination::Pagination,
        path::{NetworkPath, SnowflakePath},
        permissions::Require,
    },
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnodes::networking::{
        AddressPoolInput, AliasInput, AllocationPage, BridgeInput, Operation, Outcome,
        PortPoolInput, Resource, Settings,
    },
    state::AppState,
};
use axum::{Extension, extract::State};

pub async fn aliases(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Aliases>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    let service = &state.services.vnodes;
    service.get(id).await?;
    Ok(ApiResponse::ok(service.allocation_aliases(id).await?))
}

pub async fn set_alias(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesManageAllocationAliases as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<AliasInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .set_allocation_alias(&access.actor.principal, id, input)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn allocations(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
    page: Pagination,
) -> Result<ApiResponse<AllocationPage>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    access.actor.require(Permission::InstancesView)?;
    access.actor.require(Permission::InstancesNetworking)?;
    let data = state
        .services
        .vnodes
        .allocations(id, page.before, page.limit)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn create_network(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesCreateNetwork as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<BridgeInput>,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Create(Settings::Bridge(input)),
        )
        .await?;
    Ok(ApiResponse::created(output))
}

pub async fn create_ip_pool(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesCreateIpPool as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<AddressPoolInput>,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Create(Settings::Addresses(input)),
        )
        .await?;
    Ok(ApiResponse::created(output))
}

pub async fn create_port_pool(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesCreatePortPool as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<PortPoolInput>,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Create(Settings::Ports(input)),
        )
        .await?;
    Ok(ApiResponse::created(output))
}

pub async fn reconcile(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesReconcileNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(&access.actor.principal, id, Operation::Reconcile)
        .await?;
    Ok(ApiResponse::ok(output))
}

pub async fn inspect(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    Extension(resource): Extension<Resource>,
    NetworkPath(id, name): NetworkPath,
) -> Result<ApiResponse<Outcome>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    Ok(ApiResponse::ok(
        state
            .services
            .vnodes
            .network_resource(id, resource, &name)
            .await?,
    ))
}

pub async fn delete(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    Extension(resource): Extension<Resource>,
    NetworkPath(id, name): NetworkPath,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Delete(resource, name),
        )
        .await?;
    Ok(ApiResponse::ok(output))
}

pub async fn update_network(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdateNetwork as u16 }>,
    NetworkPath(id, name): NetworkPath,
    Json(input): Json<BridgeInput>,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Update(name, Settings::Bridge(input)),
        )
        .await?;
    Ok(ApiResponse::ok(output))
}

pub async fn address_pools(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<AddressPool>>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    Ok(ApiResponse::ok(
        state.services.vnodes.address_pools(id).await?,
    ))
}

pub async fn update_ip_pool(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdateIpPool as u16 }>,
    NetworkPath(id, name): NetworkPath,
    Json(input): Json<AddressPoolInput>,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Update(name, Settings::Addresses(input)),
        )
        .await?;
    Ok(ApiResponse::ok(output))
}

pub async fn port_pools(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesNetworking as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<PortPool>>, ApiError> {
    access.actor.require(Permission::VNodesView)?;
    Ok(ApiResponse::ok(state.services.vnodes.port_pools(id).await?))
}

pub async fn update_port_pool(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdatePortPool as u16 }>,
    NetworkPath(id, name): NetworkPath,
    Json(input): Json<PortPoolInput>,
) -> Result<ApiResponse<Outcome>, ApiError> {
    let output = state
        .services
        .vnodes
        .change_networking(
            &access.actor.principal,
            id,
            Operation::Update(name, Settings::Ports(input)),
        )
        .await?;
    Ok(ApiResponse::ok(output))
}

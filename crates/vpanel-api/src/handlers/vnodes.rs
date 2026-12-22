pub mod monitoring;
pub mod networking;

use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Require, vnode_query::VNodeQuery},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    security::secret::SecretString,
    services::vnodes::{
        CreateVNodeInput, UpdateVNodeInput, VNode,
        monitoring::{VNodeHealth, placement_score},
    },
    state::AppState,
    types::{id::Snowflake, patch::Patch},
};
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct VNodeResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<VNodeHealth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_score: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement_score: Option<u8>,
    pub load_offset: i16,
    pub accepts_deployments: bool,
    pub location_accepts_deployments: bool,
    pub id: String,
    pub location_id: String,
    pub label: String,
    pub description: Option<String>,
    pub endpoint: String,
    pub maintenance_mode: bool,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct VNodePage {
    vnodes: Vec<VNodeResponse>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateVNodeRequest {
    accepts_deployments: Option<bool>,
    location_id: Snowflake,
    label: String,
    description: Option<String>,
    endpoint: String,
    api_token: SecretString,
    #[serde(default)]
    maintenance_mode: bool,
    #[serde(default)]
    load_offset: i16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateVNodeRequest {
    accepts_deployments: Option<bool>,
    location_id: Option<Snowflake>,
    label: Option<String>,
    load_offset: Option<i16>,
    #[serde(default)]
    description: Patch<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotateCredentialsRequest {
    api_token: SecretString,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeEndpointRequest {
    endpoint: String,
    api_token: SecretString,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetMaintenanceRequest {
    maintenance_mode: bool,
}

impl From<VNode> for VNodeResponse {
    fn from(entity: VNode) -> Self {
        Self {
            health: None,
            load_score: None,
            placement_score: None,
            load_offset: entity.load_offset,
            accepts_deployments: entity.accepts_deployments,
            location_accepts_deployments: entity.location_accepts_deployments,
            id: entity.id.to_string(),
            location_id: entity.location_id.to_string(),
            label: entity.label,
            description: entity.description,
            endpoint: entity.endpoint,
            maintenance_mode: entity.maintenance_mode,
            created_by: entity.created_by.map(|id| id.to_string()),
            created_at: entity.created_at,
            updated_at: entity.updated_at,
        }
    }
}

pub async fn list_vnodes(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesView as u16 }>,
    query: VNodeQuery,
) -> Result<ApiResponse<VNodePage>, ApiError> {
    let records = state
        .services
        .vnodes
        .list_vnodes(
            query.pagination.before,
            query.pagination.limit + 1,
            query.location_id,
            query.maintenance_mode,
        )
        .await?;
    let more = records.len() as i64 > query.pagination.limit;
    let can_check = access.actor.require(Permission::VNodesHealth).is_ok();
    let can_report = access.actor.require(Permission::VNodesReport).is_ok();
    let mut output = Vec::new();
    for record in records.into_iter().take(query.pagination.limit as usize) {
        let id = record.id;
        let mut node = VNodeResponse::from(record);
        if (can_check || can_report)
            && let Some(summary) = state
                .services
                .vnodes
                .last_summary(id, node.updated_at)
                .await
        {
            if can_check {
                node.health = Some(summary.health);
            }
            if can_report {
                node.load_score = summary.load_score;
                node.placement_score = placement_score(
                    node.load_score,
                    node.load_offset,
                    node.maintenance_mode
                        || !node.accepts_deployments
                        || !node.location_accepts_deployments,
                );
            }
        }
        output.push(node);
    }
    let records = output;
    let next_cursor = if more {
        records.last().map(|record| record.id.clone())
    } else {
        None
    };

    Ok(ApiResponse::ok(VNodePage {
        vnodes: records,
        next_cursor,
    }))
}

pub async fn get_vnode(
    State(state): State<AppState>,
    _access: Require<{ Permission::VNodesView as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    let record = state.services.vnodes.get_vnode(id).await?;

    Ok(ApiResponse::ok(record.into()))
}

pub async fn create_vnode(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesCreate as u16 }>,
    Json(input): Json<CreateVNodeRequest>,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    let node = state
        .services
        .vnodes
        .create_vnode(
            &access.actor.principal,
            CreateVNodeInput {
                location_id: input.location_id.0,
                label: input.label,
                description: input.description,
                endpoint: input.endpoint,
                api_token: input.api_token,
                maintenance_mode: input.maintenance_mode,
                load_offset: input.load_offset,
                accepts_deployments: input.accepts_deployments.unwrap_or(true),
            },
        )
        .await?;

    Ok(ApiResponse::created(node.into()))
}

pub async fn update_vnode(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdate as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<UpdateVNodeRequest>,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    let node = state
        .services
        .vnodes
        .update_vnode(
            &access.actor.principal,
            id,
            UpdateVNodeInput {
                location_id: input.location_id.map(|id| id.0),
                label: input.label,
                load_offset: input.load_offset,
                accepts_deployments: input.accepts_deployments,
                description: input.description,
            },
        )
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn delete_vnode(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesDelete as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .vnodes
        .delete_vnode(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok("vNode registration deleted"))
}

pub async fn rotate_vnode_credentials(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesRotateCredentials as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<RotateCredentialsRequest>,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    let node = state
        .services
        .vnodes
        .rotate_vnode_credentials(&access.actor.principal, id, input.api_token)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn rewrap_vnode_credentials(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesRotateCredentials as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    let node = state
        .services
        .vnodes
        .rewrap_vnode_credentials(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn change_vnode_endpoint(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdateEndpoint as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<ChangeEndpointRequest>,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    access.actor.require(Permission::VNodesRotateCredentials)?;
    let node = state
        .services
        .vnodes
        .change_vnode_endpoint(&access.actor.principal, id, input.endpoint, input.api_token)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

pub async fn set_vnode_maintenance(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesSetMaintenance as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<SetMaintenanceRequest>,
) -> Result<ApiResponse<VNodeResponse>, ApiError> {
    let node = state
        .services
        .vnodes
        .set_vnode_maintenance(&access.actor.principal, id, input.maintenance_mode)
        .await?;

    Ok(ApiResponse::ok(node.into()))
}

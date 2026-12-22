use crate::{
    extractors::{json::Json, pagination::Pagination, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnode_locations::{
        CreateVNodeLocationInput, Location, PublicLocation, UpdateVNodeLocationInput,
    },
    state::AppState,
};
use axum::extract::{Query, State, rejection::QueryRejection};
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct VNodeLocationResponse {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub slug: String,
    pub country_code: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub timezone: Option<String>,
    pub provider: Option<String>,
    pub datacenter: Option<String>,
    pub is_public: bool,
    pub accepts_deployments: bool,
    pub position: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_eligible_nodes: Option<bool>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct VNodeLocationPage {
    locations: Vec<VNodeLocationResponse>,
    next_cursor: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicLocationQuery {
    country_code: Option<String>,
    city: Option<String>,
    before: Option<String>,
    limit: Option<i64>,
}

#[derive(Serialize)]
pub struct PublicLocationPage {
    locations: Vec<PublicLocation>,
    next_cursor: Option<String>,
}

impl From<Location> for VNodeLocationResponse {
    fn from(entity: Location) -> Self {
        Self {
            id: entity.id.to_string(),
            label: entity.label,
            description: entity.description,
            color_hex: entity.color_hex,
            slug: entity.slug,
            country_code: entity.country_code,
            city: entity.city,
            region: entity.region,
            latitude: entity.latitude,
            longitude: entity.longitude,
            timezone: entity.timezone,
            provider: entity.provider,
            datacenter: entity.datacenter,
            is_public: entity.is_public,
            accepts_deployments: entity.accepts_deployments,
            position: entity.position,
            has_eligible_nodes: entity.has_eligible_nodes,
            created_by: entity.created_by.map(|id| id.to_string()),
            created_at: entity.created_at,
            updated_at: entity.updated_at,
        }
    }
}

pub async fn list_vnode_locations(
    State(state): State<AppState>,
    _access: Require<{ Permission::LocationsView as u16 }>,
    pagination: Pagination,
) -> Result<ApiResponse<VNodeLocationPage>, ApiError> {
    let records = state
        .services
        .vnode_locations
        .list_vnode_locations(pagination.before, pagination.limit + 1)
        .await?;
    let more = records.len() as i64 > pagination.limit;
    let records: Vec<VNodeLocationResponse> = records
        .into_iter()
        .take(pagination.limit as usize)
        .map(VNodeLocationResponse::from)
        .collect();
    let next_cursor = if more {
        records.last().map(|record| record.id.clone())
    } else {
        None
    };

    Ok(ApiResponse::ok(VNodeLocationPage {
        locations: records,
        next_cursor,
    }))
}

pub async fn get_vnode_location(
    State(state): State<AppState>,
    _access: Require<{ Permission::LocationsView as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<VNodeLocationResponse>, ApiError> {
    let record = state
        .services
        .vnode_locations
        .get_vnode_location(id)
        .await?;

    Ok(ApiResponse::ok(record.into()))
}

pub async fn list_public_locations(
    State(state): State<AppState>,
    query: Result<Query<PublicLocationQuery>, QueryRejection>,
) -> Result<ApiResponse<PublicLocationPage>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::BadRequest("Invalid location filters"))?;
    let page = Pagination::new(query.before.as_deref(), query.limit)?;
    let mut locations = state
        .services
        .vnode_locations
        .list_public_locations(page.before, page.limit + 1, query.country_code, query.city)
        .await?;
    let more = locations.len() > page.limit as usize;
    locations.truncate(page.limit as usize);
    let next_cursor = locations
        .last()
        .filter(|_| more)
        .map(|location| location.id.clone());
    Ok(ApiResponse::ok(PublicLocationPage {
        locations,
        next_cursor,
    }))
}

pub async fn create_vnode_location(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsCreate as u16 }>,
    Json(input): Json<CreateVNodeLocationInput>,
) -> Result<ApiResponse<VNodeLocationResponse>, ApiError> {
    let location = state
        .services
        .vnode_locations
        .create_vnode_location(&access.actor.principal, input)
        .await?;

    Ok(ApiResponse::created(location.into()))
}

pub async fn update_vnode_location(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsUpdate as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<UpdateVNodeLocationInput>,
) -> Result<ApiResponse<VNodeLocationResponse>, ApiError> {
    let location = state
        .services
        .vnode_locations
        .update_vnode_location(&access.actor.principal, id, input)
        .await?;

    Ok(ApiResponse::ok(location.into()))
}

pub async fn delete_vnode_location(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsDelete as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .vnode_locations
        .delete_vnode_location(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok("vNode location deleted"))
}

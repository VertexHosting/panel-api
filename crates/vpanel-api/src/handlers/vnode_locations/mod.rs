mod create;
mod model;
mod update;

use crate::{
    extractors::{pagination::Pagination, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnode_locations::PublicLocation,
    state::AppState,
};
use axum::extract::{Query, State, rejection::QueryRejection};
use serde::Serialize;

pub use self::{
    create::create,
    model::Output,
    update::{delete, update},
};

#[derive(Serialize)]
pub struct ListOutput {
    locations: Vec<Output>,
    next_cursor: Option<String>,
}

pub async fn list(
    State(state): State<AppState>,
    _access: Require<{ Permission::LocationsView as u16 }>,
    pagination: Pagination,
) -> Result<ApiResponse<ListOutput>, ApiError> {
    let records = state
        .services
        .vnode_locations
        .list(pagination.before, pagination.limit + 1)
        .await?;
    let more = records.len() as i64 > pagination.limit;
    let records: Vec<Output> = records
        .into_iter()
        .take(pagination.limit as usize)
        .map(Output::from)
        .collect();
    let next_cursor = if more {
        records.last().map(|record| record.id.clone())
    } else {
        None
    };

    Ok(ApiResponse::ok(ListOutput {
        locations: records,
        next_cursor,
    }))
}

pub async fn get(
    State(state): State<AppState>,
    _access: Require<{ Permission::LocationsView as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Output>, ApiError> {
    let record = state.services.vnode_locations.get(id).await?;

    Ok(ApiResponse::ok(record.into()))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryQuery {
    country_code: Option<String>,
    city: Option<String>,
    before: Option<String>,
    limit: Option<i64>,
}

#[derive(Serialize)]
pub struct Directory {
    locations: Vec<PublicLocation>,
    next_cursor: Option<String>,
}

pub async fn directory(
    State(state): State<AppState>,
    query: Result<Query<DirectoryQuery>, QueryRejection>,
) -> Result<ApiResponse<Directory>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::BadRequest("Invalid location filters"))?;
    let page = Pagination::new(query.before.as_deref(), query.limit)?;
    let mut locations = state
        .services
        .vnode_locations
        .public_list(page.before, page.limit + 1, query.country_code, query.city)
        .await?;
    let more = locations.len() > page.limit as usize;
    locations.truncate(page.limit as usize);
    let next_cursor = locations
        .last()
        .filter(|_| more)
        .map(|location| location.id.clone());
    Ok(ApiResponse::ok(Directory {
        locations,
        next_cursor,
    }))
}

mod create;
mod model;
mod update;

use crate::{
    extractors::{pagination::Pagination, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;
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

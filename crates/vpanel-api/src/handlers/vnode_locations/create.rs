use super::Output;
use crate::{
    extractors::{json::Json, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnode_locations::create,
    state::AppState,
};
use axum::extract::State;

pub async fn create(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsCreate as u16 }>,
    Json(input): Json<create::Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let location = state
        .services
        .vnode_locations
        .create(&access.actor.principal, input)
        .await?;

    Ok(ApiResponse::created(location.into()))
}

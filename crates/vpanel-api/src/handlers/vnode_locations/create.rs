use super::Output;
use crate::{
    extractors::{json::Json, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnode_locations::create,
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    label: String,
    description: Option<String>,
    color_hex: Option<String>,
    slug: String,
}

pub async fn create(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsCreate as u16 }>,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let location = state
        .services
        .vnode_locations
        .create(
            &access.actor.principal,
            create::Input {
                label: input.label,
                description: input.description,
                color_hex: input.color_hex,
                slug: input.slug,
            },
        )
        .await?;

    Ok(ApiResponse::created(location.into()))
}

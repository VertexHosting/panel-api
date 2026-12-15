use super::Output;
use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnode_locations::update,
    state::AppState,
    types::patch::Patch,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    label: Option<String>,
    #[serde(default)]
    description: Patch<String>,
    #[serde(default)]
    color_hex: Patch<String>,
    slug: Option<String>,
}

pub async fn update(
    State(state): State<AppState>,
    access: Require<{ Permission::LocationsUpdate as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let location = state
        .services
        .vnode_locations
        .update(
            &access.actor.principal,
            id,
            update::Input {
                label: input.label,
                description: input.description,
                color_hex: input.color_hex,
                slug: input.slug,
            },
        )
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

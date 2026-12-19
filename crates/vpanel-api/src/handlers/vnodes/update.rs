use super::Output;
use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::vnodes::update,
    state::AppState,
    types::{id::Snowflake, patch::Patch},
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    accepts_deployments: Option<bool>,
    location_id: Option<Snowflake>,
    label: Option<String>,
    load_offset: Option<i16>,
    #[serde(default)]
    description: Patch<String>,
}

pub async fn update(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesUpdate as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let node = state
        .services
        .vnodes
        .update(
            &access.actor.principal,
            id,
            update::Input {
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

pub async fn delete(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesDelete as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .vnodes
        .delete(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok("vNode registration deleted"))
}

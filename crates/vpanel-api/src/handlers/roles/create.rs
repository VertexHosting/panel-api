use super::Output;
use crate::{
    extractors::{json::Json, permissions::Require},
    permissions::{Bitfield, Permission},
    response::{ApiError, ApiResponse},
    services::roles::create,
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    name: String,
    description: Option<String>,
    color_hex: Option<String>,
    #[serde(default)]
    permissions: Bitfield,
    #[serde(default)]
    instance_permissions: Bitfield,
    position: Option<i32>,
}

pub async fn create(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesCreate as u16 }>,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let role = state
        .services
        .roles
        .create(
            &access.actor.principal,
            create::Input {
                name: input.name,
                description: input.description,
                color_hex: input.color_hex,
                permissions: input.permissions,
                instance_permissions: input.instance_permissions,
                position: input.position,
            },
        )
        .await?;

    Ok(ApiResponse::created(role.into()))
}

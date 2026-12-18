use super::Output;
use crate::{
    extractors::{
        json::Json,
        path::SnowflakePath,
        permissions::{Member, Require},
    },
    permissions::{Bitfield, Permission},
    response::{ApiError, ApiResponse},
    services::roles::update,
    state::AppState,
    types::patch::Patch,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    name: Option<String>,
    #[serde(default)]
    description: Patch<String>,
    #[serde(default)]
    color_hex: Patch<String>,
    permissions: Option<Bitfield>,
    instance_permissions: Option<Bitfield>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionInput {
    position: i32,
}

pub async fn update(
    State(state): State<AppState>,
    Member(actor): Member,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let role = state
        .services
        .roles
        .update(
            &actor.principal,
            id,
            update::Input {
                name: input.name,
                description: input.description,
                color_hex: input.color_hex,
                permissions: input.permissions,
                instance_permissions: input.instance_permissions,
            },
        )
        .await?;

    Ok(ApiResponse::ok(role.into()))
}

pub async fn move_role(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesReorder as u16 }>,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<PositionInput>,
) -> Result<ApiResponse<Output>, ApiError> {
    let role = state
        .services
        .roles
        .move_role(&access.actor.principal, id, input.position)
        .await?;

    Ok(ApiResponse::ok(role.into()))
}

pub async fn delete(
    State(state): State<AppState>,
    access: Require<{ Permission::RolesDelete as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .roles
        .delete(&access.actor.principal, id)
        .await?;

    Ok(ApiResponse::ok("Role deleted"))
}

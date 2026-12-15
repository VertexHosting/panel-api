mod create;
mod membership;
mod model;
mod update;

use crate::{
    extractors::{path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;

pub use self::membership::{
    assign, member_permissions, member_roles, members, own_permissions, own_roles, revoke,
};
pub use self::{
    create::create,
    model::Output,
    update::{delete, move_role, update},
};

pub async fn list(
    State(state): State<AppState>,
    _access: Require<{ Permission::RolesView as u16 }>,
) -> Result<ApiResponse<Vec<Output>>, ApiError> {
    let roles = state.services.roles.list().await?;

    Ok(ApiResponse::ok(
        roles.into_iter().map(Output::from).collect(),
    ))
}

pub async fn get(
    State(state): State<AppState>,
    _access: Require<{ Permission::RolesView as u16 }>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Output>, ApiError> {
    let role = state.services.roles.get(id).await?;

    Ok(ApiResponse::ok(role.into()))
}

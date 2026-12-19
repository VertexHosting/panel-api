use super::Output;
use crate::{
    extractors::{json::Json, permissions::Member},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::profile::UpdateInput,
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    username: Option<String>,
    name: Option<String>,
}

pub async fn update(
    State(state): State<AppState>,
    Member(actor): Member,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    if input.username.is_some() {
        actor.require(Permission::ProfileUpdateUsername)?;
    }

    if input.name.is_some() {
        actor.require(Permission::ProfileUpdateName)?;
    }

    state
        .services
        .limits
        .check(
            "profile-update",
            &actor.principal.session()?.user_id.to_string(),
            30,
            60,
        )
        .await?;

    let user = state
        .services
        .profile
        .update(
            &actor.principal,
            UpdateInput {
                username: input.username,
                name: input.name,
            },
        )
        .await?;

    Ok(ApiResponse::ok(user.into()))
}

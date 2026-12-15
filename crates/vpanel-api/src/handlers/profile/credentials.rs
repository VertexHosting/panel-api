use crate::{
    extractors::{json::Json, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordInput {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailInput {
    email: String,
    current_password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    current_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileChangePassword as u16 }>,
    Json(input): Json<PasswordInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .profile
        .change_password(
            &access.actor.principal,
            input.current_password,
            input.new_password,
        )
        .await?;

    Ok(ApiResponse::ok("Password changed; sign in again"))
}

pub async fn change_email(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileChangeEmail as u16 }>,
    Json(input): Json<EmailInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .auth
        .request_email_change(&access.actor.principal, input.email, input.current_password)
        .await?;

    Ok(ApiResponse::accepted(
        "Check the new email address for confirmation instructions",
    ))
}

pub async fn delete(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileDelete as u16 }>,
    Json(input): Json<DeleteInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .profile
        .delete(&access.actor.principal, input.current_password)
        .await?;

    Ok(ApiResponse::ok("Account deleted"))
}

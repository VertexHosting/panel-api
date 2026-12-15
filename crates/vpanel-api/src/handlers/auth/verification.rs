use crate::{
    extractors::{client::Client, json::Json},
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

const GENERIC_DELIVERY_MESSAGE: &str = "If the account is eligible, instructions will be sent";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailInput {
    email: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenInput {
    token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetInput {
    token: String,
    password: String,
}

pub async fn resend_verification(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<EmailInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("resend-ip", &client.ip, 10, 900)
        .await?;
    state.services.auth.resend_verification(input.email).await?;

    Ok(ApiResponse::accepted(GENERIC_DELIVERY_MESSAGE))
}

pub async fn forgot_password(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<EmailInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("forgot-password-ip", &client.ip, 10, 900)
        .await?;
    state
        .services
        .auth
        .request_password_reset(input.email)
        .await?;

    Ok(ApiResponse::accepted(GENERIC_DELIVERY_MESSAGE))
}

pub async fn verify_email(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<TokenInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("verify-email-ip", &client.ip, 30, 900)
        .await?;
    state.services.auth.verify_email(input.token).await?;

    Ok(ApiResponse::ok("Email verified"))
}

pub async fn verify_email_change(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<TokenInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("verify-email-change-ip", &client.ip, 30, 900)
        .await?;
    state.services.auth.verify_email_change(input.token).await?;

    Ok(ApiResponse::ok("Email changed; sign in again"))
}

pub async fn reset_password(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<ResetInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("reset-password-ip", &client.ip, 10, 900)
        .await?;
    state
        .services
        .auth
        .reset_password(input.token, input.password)
        .await?;

    Ok(ApiResponse::ok("Password reset; sign in again"))
}

pub async fn setup(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<ResetInput>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("setup-ip", &client.ip, 10, 900)
        .await?;
    state
        .services
        .auth
        .complete_setup(input.token, input.password)
        .await?;
    Ok(ApiResponse::ok("Account ready. You can now sign in."))
}

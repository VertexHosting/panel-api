use crate::{
    browser_security::{CookiePolicy, cookie_header},
    extractors::{client::Client, json::Json},
    response::{ApiError, ApiResponse},
    services::auth::{LoginInput, RegisterInput},
    state::AppState,
};
use axum::{
    extract::{Extension, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

const GENERIC_DELIVERY_MESSAGE: &str = "If the account is eligible, instructions will be sent";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    token_type: &'static str,
    session_id: String,
    expires_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    username: String,
    name: String,
    email: String,
    password: String,
    accepted_tos_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailRequest {
    email: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerificationTokenRequest {
    token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordResetRequest {
    token: String,
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    client: Client,
    Extension(policy): Extension<CookiePolicy>,
    headers: HeaderMap,
    Json(input): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    state
        .services
        .rate_limits
        .check("login-ip", &client.ip, 30, 900)
        .await?;

    let session = state
        .services
        .auth
        .login(LoginInput {
            email: input.email,
            password: input.password,
            ip: client.ip,
            user_agent: client.user_agent,
        })
        .await?;

    let browser = headers.contains_key("x-vpanel-client");
    let cookie = cookie_header(
        &session.token,
        (session.expires_at - Utc::now()).num_seconds().max(0),
        policy.secure,
    );
    let output = LoginResponse {
        token: if browser { None } else { Some(session.token) },
        token_type: "Bearer",
        session_id: session.session_id.to_string(),
        expires_at: session.expires_at,
    };

    let mut response = ApiResponse::ok(output).into_response();
    if browser {
        response.headers_mut().insert(
            header::SET_COOKIE,
            HeaderValue::from_str(&cookie).map_err(|_| ApiError::Unauthorized)?,
        );
    }
    Ok(response)
}

pub async fn register(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<RegisterRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("register-ip", &client.ip, 5, 60 * 30)
        .await?;

    let input = RegisterInput {
        username: input.username,
        name: input.name,
        email: input.email,
        password: input.password,
        accepted_tos_version: input.accepted_tos_version,
    };

    state.services.auth.register(input).await?;

    Ok(ApiResponse::accepted(
        "If registration is available, verification instructions will be sent",
    ))
}

pub async fn review_login_ip(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<VerificationTokenRequest>,
) -> Result<ApiResponse<String>, ApiError> {
    state
        .services
        .rate_limits
        .check("review-login-ip", &client.ip, 30, 900)
        .await?;
    let ip = state.services.auth.review_login_ip(input.token).await?;
    Ok(ApiResponse::ok(ip))
}

pub async fn approve_login_ip(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<VerificationTokenRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("recognize-ip", &client.ip, 30, 900)
        .await?;
    state.services.auth.approve_login_ip(input.token).await?;
    Ok(ApiResponse::ok(
        "IP address approved. Sign in again on the original device.",
    ))
}

pub async fn resend_verification_email(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<EmailRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("resend-ip", &client.ip, 10, 900)
        .await?;
    state
        .services
        .auth
        .resend_verification_email(input.email)
        .await?;

    Ok(ApiResponse::accepted(GENERIC_DELIVERY_MESSAGE))
}

pub async fn request_password_reset(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<EmailRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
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
    Json(input): Json<VerificationTokenRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("verify-email-ip", &client.ip, 30, 900)
        .await?;
    state.services.auth.verify_email(input.token).await?;

    Ok(ApiResponse::ok("Email verified"))
}

pub async fn verify_email_change(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<VerificationTokenRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("verify-email-change-ip", &client.ip, 30, 900)
        .await?;
    state.services.auth.verify_email_change(input.token).await?;

    Ok(ApiResponse::ok("Email changed; sign in again"))
}

pub async fn reset_password(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<PasswordResetRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("reset-password-ip", &client.ip, 10, 900)
        .await?;
    state
        .services
        .auth
        .reset_password(input.token, input.password)
        .await?;

    Ok(ApiResponse::ok("Password reset; sign in again"))
}

pub async fn complete_setup(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<PasswordResetRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .rate_limits
        .check("setup-ip", &client.ip, 10, 900)
        .await?;
    state
        .services
        .auth
        .complete_setup(input.token, input.password)
        .await?;
    Ok(ApiResponse::ok("Account ready. You can now sign in."))
}

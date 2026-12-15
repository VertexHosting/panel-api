use crate::api::browser::{CookiePolicy, cookie_header};
use crate::{
    extractors::{client::Client, json::Json},
    response::{ApiError, ApiResponse},
    services::auth::login,
    state::AppState,
};
use axum::{
    extract::{Extension, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    email: String,
    password: String,
}

#[derive(Serialize)]
pub struct Output {
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    token_type: &'static str,
    session_id: String,
    expires_at: DateTime<Utc>,
}

pub async fn login(
    State(state): State<AppState>,
    client: Client,
    Extension(policy): Extension<CookiePolicy>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Result<Response, ApiError> {
    state
        .services
        .limits
        .check("login-ip", &client.ip, 30, 900)
        .await?;

    let session = state
        .services
        .auth
        .login(login::Input {
            email: input.email,
            password: input.password,
            ip: Some(client.ip),
            user_agent: client.user_agent,
        })
        .await?;

    let browser = headers.contains_key("x-vpanel-client");
    let cookie = cookie_header(
        &session.token,
        (session.expires_at - Utc::now()).num_seconds().max(0),
        policy.secure,
    );
    let output = Output {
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

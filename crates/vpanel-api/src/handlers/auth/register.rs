use crate::{
    extractors::{client::Client, json::Json},
    response::{ApiError, ApiResponse},
    services::auth::register,
    state::AppState,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    username: String,
    name: String,
    email: String,
    password: String,
    accepted_tos_version: Option<String>,
}

pub async fn register(
    State(state): State<AppState>,
    client: Client,
    Json(input): Json<Input>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .limits
        .check("register-ip", &client.ip, 5, 3600)
        .await?;

    let input = register::Input {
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

use crate::{
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;

pub async fn live() -> ApiResponse<&'static str> {
    ApiResponse::ok("alive")
}

pub async fn ready(State(state): State<AppState>) -> Result<ApiResponse<&'static str>, ApiError> {
    if state.services.health.ready().await {
        Ok(ApiResponse::ok("ready"))
    } else {
        Err(ApiError::Unavailable)
    }
}

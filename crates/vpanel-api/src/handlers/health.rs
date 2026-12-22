use crate::{
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;

pub async fn check_liveness() -> ApiResponse<&'static str> {
    ApiResponse::ok("alive")
}

pub async fn check_readiness(
    State(state): State<AppState>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    if state.services.health.check_readiness().await {
        Ok(ApiResponse::ok("ready"))
    } else {
        Err(ApiError::Unavailable)
    }
}

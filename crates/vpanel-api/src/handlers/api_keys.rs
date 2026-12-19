use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    response::{ApiError, ApiResponse},
    services::api_keys::{Create, Issued, Keys, Scope},
    state::AppState,
};
use axum::{Extension, extract::State};

pub async fn list(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
) -> Result<ApiResponse<Keys>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.api_keys.list(&actor, scope).await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Json(input): Json<Create>,
) -> Result<ApiResponse<Issued>, ApiError> {
    Ok(ApiResponse::created(
        state.services.api_keys.create(&actor, scope, input).await?,
    ))
}

pub async fn revoke(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .api_keys
        .revoke(&actor.principal, scope, id)
        .await?;
    Ok(ApiResponse::ok("API key revoked"))
}

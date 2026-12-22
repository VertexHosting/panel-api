use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    response::{ApiError, ApiResponse},
    services::api_keys::{ApiKeyList, ApiKeyScope, CreateApiKeyInput, IssuedApiKey},
    state::AppState,
};
use axum::{Extension, extract::State};

pub async fn list_api_keys(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<ApiKeyScope>,
) -> Result<ApiResponse<ApiKeyList>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.api_keys.list_api_keys(&actor, scope).await?,
    ))
}

pub async fn create_api_key(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<ApiKeyScope>,
    Json(input): Json<CreateApiKeyInput>,
) -> Result<ApiResponse<IssuedApiKey>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .api_keys
            .create_api_key(&actor, scope, input)
            .await?,
    ))
}

pub async fn revoke_api_key(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<ApiKeyScope>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .api_keys
        .revoke_api_key(&actor.principal, scope, id)
        .await?;
    Ok(ApiResponse::ok("API key revoked"))
}

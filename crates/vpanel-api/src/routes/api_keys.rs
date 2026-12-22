use crate::{handlers::api_keys, services::api_keys::ApiKeyScope, state::AppState};
use axum::{
    Extension, Router,
    routing::{delete, get},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/me/api-keys",
            get(api_keys::list_api_keys)
                .post(api_keys::create_api_key)
                .layer(Extension(ApiKeyScope::Personal)),
        )
        .route(
            "/me/api-keys/{id}",
            delete(api_keys::revoke_api_key).layer(Extension(ApiKeyScope::Personal)),
        )
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api-keys",
            get(api_keys::list_api_keys)
                .post(api_keys::create_api_key)
                .layer(Extension(ApiKeyScope::Panel)),
        )
        .route(
            "/api-keys/{id}",
            delete(api_keys::revoke_api_key).layer(Extension(ApiKeyScope::Panel)),
        )
}

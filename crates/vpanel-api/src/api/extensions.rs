use crate::{handlers::extensions as handlers, state::AppState};
use axum::{
    Router,
    routing::{get, post, put},
};

pub fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/extensions", get(handlers::list).post(handlers::install))
        .route("/extensions/editor/open", post(handlers::editor::open))
        .route("/extensions/editor/build", post(handlers::editor::build))
        .route(
            "/extensions/editor/preview",
            post(handlers::editor::preview),
        )
        .route("/extensions/{id}/editor", get(handlers::editor::stored))
        .route(
            "/extensions/host",
            get(handlers::host_status).put(handlers::update_host),
        )
        .route(
            "/extensions/{id}",
            put(handlers::replace).delete(handlers::delete),
        )
        .route("/extensions/{id}/download", get(handlers::download))
        .route("/extensions/{id}/settings", put(handlers::configure))
        .route("/extensions/{id}/secret", post(handlers::rotate))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/extensions", get(handlers::registry))
        .route("/me/extensions/{slug}/launch", post(handlers::launch))
        .route("/me/extensions/{slug}/authorize", post(handlers::authorize))
        .route("/extensions/{slug}/exchange", post(handlers::exchange))
}

// Never mount user-supplied web content on the API router.
pub fn assets(state: AppState) -> Router {
    Router::new()
        .route("/{ticket}/{*path}", get(handlers::asset))
        .layer(axum::middleware::from_fn(super::response_headers))
        .with_state(state)
}

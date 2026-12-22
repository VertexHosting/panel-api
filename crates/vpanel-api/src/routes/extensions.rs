use crate::{handlers::extensions, state::AppState};
use axum::{
    Router,
    routing::{get, post, put},
};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/extensions",
            get(extensions::list_extensions).post(extensions::install_extension),
        )
        .route(
            "/extensions/editor/open",
            post(extensions::editor::open_extension_editor),
        )
        .route(
            "/extensions/editor/build",
            post(extensions::editor::build_extension),
        )
        .route(
            "/extensions/editor/preview",
            post(extensions::editor::preview_extension_draft),
        )
        .route(
            "/extensions/{id}/editor",
            get(extensions::editor::edit_stored_extension),
        )
        .route(
            "/extensions/host",
            get(extensions::get_extension_host).put(extensions::update_extension_host),
        )
        .route(
            "/extensions/{id}",
            put(extensions::replace_extension).delete(extensions::delete_extension),
        )
        .route(
            "/extensions/{id}/download",
            get(extensions::download_extension),
        )
        .route(
            "/extensions/{id}/settings",
            put(extensions::configure_extension),
        )
        .route(
            "/extensions/{id}/secret",
            post(extensions::rotate_extension_secret),
        )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/extensions", get(extensions::list_available_extensions))
        .route(
            "/me/extensions/{slug}/launch",
            post(extensions::launch_extension),
        )
        .route(
            "/me/extensions/{slug}/authorize",
            post(extensions::authorize_extension),
        )
        .route(
            "/extensions/{slug}/exchange",
            post(extensions::exchange_extension_ticket),
        )
}

// Never mount user-supplied web content on the API router.
pub fn assets(state: AppState) -> Router {
    Router::new()
        .route("/{ticket}/{*path}", get(extensions::get_extension_asset))
        .layer(axum::middleware::from_fn(super::response_headers))
        .with_state(state)
}

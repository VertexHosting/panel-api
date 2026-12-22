use crate::{handlers::blueprints, state::AppState};
use axum::{
    Router,
    routing::{get, post},
};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/blueprints",
            get(blueprints::list_blueprints).post(blueprints::upload_blueprint),
        )
        .route(
            "/blueprints/{id}",
            get(blueprints::preview_blueprint)
                .put(blueprints::replace_blueprint)
                .delete(blueprints::delete_blueprint),
        )
        .route(
            "/blueprints/{id}/download",
            get(blueprints::download_blueprint),
        )
        .route(
            "/blueprints/editor/open",
            post(blueprints::editor::open_blueprint_editor),
        )
        .route(
            "/blueprints/editor/build",
            post(blueprints::editor::build_blueprint),
        )
        .route(
            "/blueprints/{id}/editor",
            get(blueprints::editor::edit_stored_blueprint),
        )
        .route(
            "/blueprints/inspect",
            post(blueprints::upload::inspect_blueprint),
        )
}

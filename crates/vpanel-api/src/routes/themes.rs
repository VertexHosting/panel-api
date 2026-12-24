use crate::{
    extractors::permissions::Require, handlers::themes, permissions::Permission, state::AppState,
};
use axum::{
    Router, middleware,
    routing::{get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/themes", get(themes::list_selectable_themes))
        .route(
            "/me/themes/{id}/thumbnail",
            get(themes::get_selectable_thumbnail),
        )
        .route("/themes/{id}/theme.css", get(themes::get_theme_stylesheet))
        .route("/themes/{id}/assets/{*path}", get(themes::get_theme_asset))
}

pub(super) fn admin_routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route(
            "/themes",
            get(themes::list_themes).post(themes::import_theme),
        )
        .route(
            "/themes/{id}",
            put(themes::editor::replace_theme).delete(themes::delete_theme),
        )
        .route(
            "/themes/editor/open",
            post(themes::editor::open_theme_editor),
        )
        .route("/themes/editor/build", post(themes::editor::build_theme))
        .route(
            "/themes/editor/preview",
            post(themes::editor::preview_theme_draft),
        )
        .route(
            "/themes/{id}/editor",
            get(themes::editor::edit_stored_theme),
        )
        .route("/themes/{id}/download", get(themes::download_theme))
        .route(
            "/themes/{id}/availability",
            put(themes::set_theme_availability),
        )
        .route("/themes/{id}/thumbnail", get(themes::get_theme_thumbnail))
        .route("/themes/{id}/preview", get(themes::preview_theme))
        .route(
            "/themes/{id}/preview/assets/{*path}",
            get(themes::get_theme_preview_asset),
        )
        .route_layer(middleware::from_extractor_with_state::<
            Require<{ Permission::PanelConfigView as u16 }>,
            _,
        >(state))
}

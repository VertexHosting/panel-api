use crate::{handlers::panel_config, state::AppState};
use axum::{
    Router,
    routing::{get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/panel-config", get(panel_config::get_panel_config))
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/panel-config/presets",
            get(panel_config::list_config_presets).post(panel_config::create_config_preset),
        )
        .route(
            "/panel-config/presets/{id}",
            put(panel_config::update_config_preset).delete(panel_config::delete_config_preset),
        )
        .route(
            "/panel-config/presets/{id}/activate",
            post(panel_config::activate_config_preset),
        )
}

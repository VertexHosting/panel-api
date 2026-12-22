use crate::{handlers::panel_settings, state::AppState};
use axum::{
    Router,
    routing::{get, post},
};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/panel-config/settings",
            get(panel_settings::get_panel_settings).patch(panel_settings::update_panel_settings),
        )
        .route(
            "/panel-config/settings/smtp/check",
            post(panel_settings::check_smtp),
        )
}

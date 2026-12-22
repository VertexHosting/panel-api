use crate::{handlers::help, state::AppState};
use axum::{Router, routing::get};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/help", get(help::list_help_guides))
}

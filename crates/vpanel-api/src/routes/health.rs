use crate::{handlers::health, state::AppState};
use axum::{Router, routing::get};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(health::check_liveness))
        .route("/ready", get(health::check_readiness))
}

use crate::{handlers::access, state::AppState};
use axum::{Router, routing::get};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/permissions", get(access::list_permissions))
}

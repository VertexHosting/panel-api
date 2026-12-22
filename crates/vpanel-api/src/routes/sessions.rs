use crate::{handlers::sessions, state::AppState};
use axum::{
    Router,
    routing::{delete, get},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/me/sessions",
            get(sessions::list_sessions).delete(sessions::revoke_all_sessions),
        )
        .route("/me/sessions/{id}", delete(sessions::revoke_session))
}

use crate::{handlers::users, state::AppState};
use axum::{
    Router,
    routing::{delete, get, post},
};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(users::list_users).post(users::create_user))
        .route(
            "/users/{user_id}",
            get(users::get_user)
                .patch(users::update_user)
                .delete(users::delete_user),
        )
        .route("/users/{user_id}/enable", post(users::enable_user))
        .route("/users/{user_id}/disable", post(users::disable_user))
        .route(
            "/users/{user_id}/send-link",
            post(users::send_user_account_link),
        )
        .route(
            "/users/{user_id}/sessions",
            get(users::list_user_sessions).delete(users::revoke_all_user_sessions),
        )
        .route(
            "/users/{user_id}/sessions/{session_id}",
            delete(users::revoke_user_session),
        )
        .route("/users/lookup", get(users::search_users))
}

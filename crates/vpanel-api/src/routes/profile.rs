use crate::{handlers::profile, state::AppState};
use axum::{
    Router,
    routing::{get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/me",
            get(profile::get_profile)
                .patch(profile::update_profile)
                .delete(profile::delete_profile),
        )
        .route("/me/appearance", put(profile::update_appearance))
        .route("/me/password", put(profile::change_password))
        .route("/me/email", post(profile::request_email_change))
}

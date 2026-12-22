use crate::{
    handlers::{auth, sessions},
    state::AppState,
};
use axum::{Router, routing::post};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/setup", post(auth::complete_setup))
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/recognize-ip/review", post(auth::review_login_ip))
        .route("/auth/recognize-ip", post(auth::approve_login_ip))
        .route("/auth/logout", post(sessions::logout))
        .route("/auth/verify-email", post(auth::verify_email))
        .route("/auth/verify-email-change", post(auth::verify_email_change))
        .route(
            "/auth/resend-verification",
            post(auth::resend_verification_email),
        )
        .route("/auth/forgot-password", post(auth::request_password_reset))
        .route("/auth/reset-password", post(auth::reset_password))
}

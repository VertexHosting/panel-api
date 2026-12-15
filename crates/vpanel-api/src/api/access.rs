use crate::{
    handlers::{access, roles, users},
    state::AppState,
};
use axum::{
    Router,
    routing::{get, patch, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/permissions", get(access::catalog))
        .route("/me/permissions", get(roles::own_permissions))
        .route("/me/roles", get(roles::own_roles))
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(users::list).post(users::create))
        .route(
            "/users/{user_id}",
            get(users::get).patch(users::update).delete(users::delete),
        )
        .route(
            "/users/{user_id}/enable",
            axum::routing::post(users::enable),
        )
        .route(
            "/users/{user_id}/disable",
            axum::routing::post(users::disable),
        )
        .route(
            "/users/{user_id}/send-link",
            axum::routing::post(users::send_link),
        )
        .route(
            "/users/{user_id}/sessions",
            get(users::sessions).delete(users::revoke_all),
        )
        .route(
            "/users/{user_id}/sessions/{session_id}",
            axum::routing::delete(users::revoke),
        )
        .route("/users/lookup", get(users::lookup))
        .route("/roles", get(roles::list).post(roles::create))
        .route(
            "/roles/{id}",
            get(roles::get).patch(roles::update).delete(roles::delete),
        )
        .route("/roles/{id}/position", patch(roles::move_role))
        .route("/roles/{id}/members", get(roles::members))
        .route("/users/{user_id}/roles", get(roles::member_roles))
        .route(
            "/users/{user_id}/permissions",
            get(roles::member_permissions),
        )
        .route(
            "/users/{user_id}/roles/{role_id}",
            put(roles::assign).delete(roles::revoke),
        )
        .route("/access/audit-log", get(access::audit_log))
}

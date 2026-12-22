use crate::{handlers::roles, state::AppState};
use axum::{
    Router,
    routing::{get, patch, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/me/permissions", get(roles::get_my_permissions))
        .route("/me/roles", get(roles::list_my_roles))
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/roles", get(roles::list_roles).post(roles::create_role))
        .route(
            "/roles/{id}",
            get(roles::get_role)
                .patch(roles::update_role)
                .delete(roles::delete_role),
        )
        .route("/roles/{id}/position", patch(roles::move_role))
        .route("/roles/{id}/members", get(roles::list_role_members))
        .route("/users/{user_id}/roles", get(roles::list_user_roles))
        .route(
            "/users/{user_id}/permissions",
            get(roles::get_user_permissions),
        )
        .route(
            "/users/{user_id}/roles/{role_id}",
            put(roles::assign_role).delete(roles::revoke_role),
        )
}

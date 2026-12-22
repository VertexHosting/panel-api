use crate::{handlers::workspaces, state::AppState};
use axum::{
    Router,
    routing::{delete, get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/workspaces",
            get(workspaces::list_workspaces).post(workspaces::create_workspace),
        )
        .route(
            "/workspaces/{id}",
            get(workspaces::get_workspace)
                .patch(workspaces::rename_workspace)
                .delete(workspaces::delete_workspace),
        )
        .route(
            "/workspaces/{id}/invitations",
            post(workspaces::invite_workspace_member),
        )
        .route(
            "/workspaces/{id}/invitations/{user}",
            delete(workspaces::cancel_workspace_invitation),
        )
        .route(
            "/workspaces/{id}/members/{user}",
            put(workspaces::update_workspace_member).delete(workspaces::remove_workspace_member),
        )
        .route(
            "/workspaces/{id}/members/{user}/instances/{instance}",
            put(workspaces::update_instance_permissions),
        )
        .route(
            "/me/workspace-invitations",
            get(workspaces::list_workspace_invitations),
        )
        .route(
            "/me/workspace-invitations/{id}",
            post(workspaces::accept_workspace_invitation)
                .delete(workspaces::decline_workspace_invitation),
        )
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new().route("/workspaces/lookup", get(workspaces::search_workspaces))
}

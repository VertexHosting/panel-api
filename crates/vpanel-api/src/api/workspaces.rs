use crate::{handlers::workspaces as h, state::AppState};
use axum::{
    Router,
    routing::{delete, get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/workspaces", get(h::list).post(h::create))
        .route(
            "/workspaces/{id}",
            get(h::details).patch(h::rename).delete(h::delete),
        )
        .route("/workspaces/{id}/invitations", post(h::invite))
        .route("/workspaces/{id}/invitations/{user}", delete(h::cancel))
        .route(
            "/workspaces/{id}/members/{user}",
            put(h::edit).delete(h::remove),
        )
        .route(
            "/workspaces/{id}/members/{user}/instances/{instance}",
            put(h::override_guest),
        )
        .route("/me/workspace-invitations", get(h::inbox))
        .route(
            "/me/workspace-invitations/{id}",
            post(h::accept).delete(h::decline),
        )
}

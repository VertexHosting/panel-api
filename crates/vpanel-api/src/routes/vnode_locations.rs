use crate::{handlers::vnode_locations, state::AppState};
use axum::{Router, routing::get};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/public/locations",
        get(vnode_locations::list_public_locations),
    )
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/vnode-locations",
            get(vnode_locations::list_vnode_locations).post(vnode_locations::create_vnode_location),
        )
        .route(
            "/vnode-locations/{id}",
            get(vnode_locations::get_vnode_location)
                .patch(vnode_locations::update_vnode_location)
                .delete(vnode_locations::delete_vnode_location),
        )
}

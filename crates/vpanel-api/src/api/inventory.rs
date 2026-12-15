use crate::{
    handlers::vnodes::networking,
    handlers::{vnode_locations as locations, vnodes},
    services::vnodes::networking::Resource,
    state::AppState,
};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    routing::{get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/vnode-locations",
            get(locations::list).post(locations::create),
        )
        .route(
            "/vnode-locations/{id}",
            get(locations::get)
                .patch(locations::update)
                .delete(locations::delete),
        )
        .route("/vnodes", get(vnodes::list).post(vnodes::create))
        .route(
            "/vnodes/{id}",
            get(vnodes::get)
                .patch(vnodes::update)
                .delete(vnodes::delete),
        )
        .route("/vnodes/{id}/health", get(vnodes::monitoring::health))
        .route("/vnodes/{id}/report", get(vnodes::monitoring::report))
        .route(
            "/vnodes/{id}/instances/stats",
            get(vnodes::monitoring::guests),
        )
        .route(
            "/vnodes/{id}/networking/capacity",
            get(vnodes::monitoring::pools),
        )
        .route(
            "/vnodes/{id}/networks",
            get(vnodes::monitoring::bridges)
                .post(networking::create_network)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/ip-pools",
            get(networking::address_pools)
                .post(networking::create_ip_pool)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route("/vnodes/{id}/allocations", get(networking::allocations))
        .route(
            "/vnodes/{id}/allocation-aliases",
            get(networking::aliases).put(networking::set_alias),
        )
        .route(
            "/vnodes/{id}/port-pools",
            get(networking::port_pools)
                .post(networking::create_port_pool)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/networks/{name}",
            get(networking::inspect)
                .put(networking::update_network)
                .delete(networking::delete)
                .layer::<_, std::convert::Infallible>(Extension(Resource::Network))
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/ip-pools/{name}",
            get(networking::inspect)
                .put(networking::update_ip_pool)
                .delete(networking::delete)
                .layer::<_, std::convert::Infallible>(Extension(Resource::IpPool))
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/port-pools/{name}",
            get(networking::inspect)
                .put(networking::update_port_pool)
                .delete(networking::delete)
                .layer::<_, std::convert::Infallible>(Extension(Resource::PortPool))
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/networking/reconcile",
            post(networking::reconcile),
        )
        .route("/vnodes/{id}/endpoint", put(vnodes::change_endpoint))
        .route("/vnodes/{id}/credentials", put(vnodes::rotate))
        .route("/vnodes/{id}/credentials/rewrap", post(vnodes::rewrap))
        .route("/vnodes/{id}/maintenance", put(vnodes::maintenance))
}

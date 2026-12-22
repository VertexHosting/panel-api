use crate::{
    handlers::{
        instances,
        vnodes::{self, networking},
    },
    services::vnodes::networking::NetworkResource,
    state::AppState,
};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    routing::{get, post, put},
};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/vnodes",
            get(vnodes::list_vnodes).post(vnodes::create_vnode),
        )
        .route(
            "/vnodes/{id}",
            get(vnodes::get_vnode)
                .patch(vnodes::update_vnode)
                .delete(vnodes::delete_vnode),
        )
        .route("/vnodes/{id}/endpoint", put(vnodes::change_vnode_endpoint))
        .route(
            "/vnodes/{id}/credentials",
            put(vnodes::rotate_vnode_credentials),
        )
        .route(
            "/vnodes/{id}/credentials/rewrap",
            post(vnodes::rewrap_vnode_credentials),
        )
        .route(
            "/vnodes/{id}/maintenance",
            put(vnodes::set_vnode_maintenance),
        )
        .route(
            "/vnodes/{id}/health",
            get(vnodes::monitoring::get_vnode_health),
        )
        .route(
            "/vnodes/{id}/report",
            get(vnodes::monitoring::get_vnode_report),
        )
        .route(
            "/vnodes/{id}/instances/stats",
            get(vnodes::monitoring::get_instance_stats),
        )
        .route(
            "/vnodes/{id}/networking/capacity",
            get(vnodes::monitoring::get_network_capacity),
        )
        .route(
            "/vnodes/{id}/networks",
            get(vnodes::monitoring::list_networks)
                .post(networking::create_network)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/ip-pools",
            get(networking::list_ip_pools)
                .post(networking::create_ip_pool)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/allocations",
            get(networking::list_allocations),
        )
        .route(
            "/vnodes/{id}/allocation-aliases",
            get(networking::list_allocation_aliases).put(networking::set_allocation_alias),
        )
        .route(
            "/vnodes/{id}/port-pools",
            get(networking::list_port_pools)
                .post(networking::create_port_pool)
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/networks/{name}",
            get(networking::get_network_resource)
                .put(networking::update_network)
                .delete(networking::delete_network_resource)
                .layer::<_, std::convert::Infallible>(Extension(NetworkResource::Network))
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/ip-pools/{name}",
            get(networking::get_network_resource)
                .put(networking::update_ip_pool)
                .delete(networking::delete_network_resource)
                .layer::<_, std::convert::Infallible>(Extension(NetworkResource::IpPool))
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/port-pools/{name}",
            get(networking::get_network_resource)
                .put(networking::update_port_pool)
                .delete(networking::delete_network_resource)
                .layer::<_, std::convert::Infallible>(Extension(NetworkResource::PortPool))
                .layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route(
            "/vnodes/{id}/networking/reconcile",
            post(networking::reconcile_networking),
        )
        .route(
            "/vnodes/{id}/instances",
            post(instances::create_instance_on_vnode)
                .layer(DefaultBodyLimit::max(12 * 1024 * 1024 + 128 * 1024)),
        )
        .route(
            "/vnodes/{id}/instances/import",
            post(instances::import_instance),
        )
}

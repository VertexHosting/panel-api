use crate::{
    handlers::instances::{self, menu_imports, menus},
    services::instances::InstanceScope,
    state::AppState,
};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    routing::{get, post, put},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().nest(
        "/me/instances",
        shared_instance_routes(InstanceScope::Workspace),
    )
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .nest("/instances", shared_instance_routes(InstanceScope::Admin))
        .route(
            "/instances",
            post(instances::create_instance)
                .layer(DefaultBodyLimit::max(12 * 1024 * 1024 + 128 * 1024)),
        )
        .route(
            "/instances/placement",
            post(instances::preview_instance_placement).layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .route(
            "/instances/{id}/suspend",
            post(instances::set_instance_suspension::<true>),
        )
        .route(
            "/instances/{id}/unsuspend",
            post(instances::set_instance_suspension::<false>),
        )
        .route(
            "/instances/{id}/allocation-name",
            put(instances::rename_allocation),
        )
}

fn shared_instance_routes(scope: InstanceScope) -> Router<AppState> {
    Router::new()
        .route("/", get(instances::list_instances))
        .route(
            "/{id}",
            get(instances::get_instance)
                .put(instances::assign_instance)
                .delete(instances::forward_instance_request),
        )
        .route("/{id}/name", put(instances::rename_instance))
        .route(
            "/{id}/favorite",
            post(instances::set_instance_favorite::<true>),
        )
        .route(
            "/{id}/unfavorite",
            post(instances::set_instance_favorite::<false>),
        )
        .route(
            "/{id}/primary-application",
            put(instances::set_primary_application::<true>)
                .delete(instances::set_primary_application::<false>),
        )
        .merge(menu_routes())
        .route(
            "/{id}/{*path}",
            get(instances::forward_instance_request)
                .post(instances::forward_instance_request)
                .put(instances::forward_instance_request)
                .patch(instances::forward_instance_request)
                .delete(instances::forward_instance_request),
        )
        .layer(Extension(scope))
}

fn menu_routes() -> Router<AppState> {
    // Allow JSON escapes for a 256 KiB script only on the two item write routes.
    let script_body = DefaultBodyLimit::max(2 * 1024 * 1024);
    Router::new()
        .route(
            "/{id}/menus",
            get(menus::list_menus).post(menus::create_menu),
        )
        .route(
            "/{id}/menus/applications",
            get(menus::list_menu_applications),
        )
        .route(
            "/{id}/menus/import",
            get(menu_imports::preview_menu_import).post(menu_imports::import_menus),
        )
        .route(
            "/{id}/menus/import/inspect",
            post(menu_imports::inspect_menu_import),
        )
        .route(
            "/{id}/menus/{menu}",
            get(menus::get_menu)
                .put(menus::update_menu)
                .delete(menus::delete_menu),
        )
        .route("/{id}/menus/{menu}/position", put(menus::move_menu))
        .route("/{id}/menus/{menu}/values", post(menus::read_menu_values))
        .route(
            "/{id}/menus/{menu}/items",
            post(menus::create_menu_item).layer(script_body),
        )
        .route(
            "/{id}/menus/{menu}/items/{item}",
            put(menus::update_menu_item)
                .layer(script_body)
                .delete(menus::delete_menu_item),
        )
        .route(
            "/{id}/menus/{menu}/items/{item}/position",
            put(menus::move_menu_item),
        )
        .route(
            "/{id}/menus/{menu}/items/{item}/script",
            get(menus::get_menu_item_script),
        )
        .route(
            "/{id}/menus/{menu}/items/{item}/execute",
            post(menus::execute_menu_item),
        )
}

use crate::{
    handlers::{
        blueprints,
        instances::{self as h, imports, menus},
    },
    services::vnodes::instances::Scope,
    state::AppState,
};
use axum::{
    Extension, Router,
    extract::DefaultBodyLimit,
    routing::{get, post, put},
};

fn inventory(scope: Scope) -> Router<AppState> {
    Router::new()
        .route("/", get(h::list))
        .route("/{id}", get(h::get).put(h::assign).delete(h::request))
        .route("/{id}/name", put(h::rename))
        .route("/{id}/favorite", post(h::favorite::<true>))
        .route("/{id}/unfavorite", post(h::favorite::<false>))
        .route("/{id}/primary-application", put(h::primary_application))
        .merge(menu_routes())
        .route(
            "/{id}/{*path}",
            get(h::request)
                .post(h::request)
                .put(h::request)
                .patch(h::request)
                .delete(h::request),
        )
        .layer(Extension(scope))
}

fn menu_routes() -> Router<AppState> {
    // Allow JSON escapes for a 256 KiB script only on the two item write routes.
    let script_body = DefaultBodyLimit::max(2 * 1024 * 1024);
    Router::new()
        .route("/{id}/menus", get(menus::list).post(menus::create))
        .route("/{id}/menus/applications", get(menus::applications))
        .route(
            "/{id}/menus/import",
            get(imports::preview).post(imports::apply),
        )
        .route("/{id}/menus/import/inspect", post(imports::inspect))
        .route(
            "/{id}/menus/{menu}",
            get(menus::get).put(menus::update).delete(menus::delete),
        )
        .route("/{id}/menus/{menu}/position", put(menus::reorder))
        .route("/{id}/menus/{menu}/values", post(menus::values))
        .route(
            "/{id}/menus/{menu}/items",
            post(menus::create_item).layer(script_body),
        )
        .route(
            "/{id}/menus/{menu}/items/{item}",
            put(menus::update_item)
                .layer(script_body)
                .delete(menus::delete_item),
        )
        .route(
            "/{id}/menus/{menu}/items/{item}/position",
            put(menus::reorder_item),
        )
        .route("/{id}/menus/{menu}/items/{item}/script", get(menus::script))
        .route(
            "/{id}/menus/{menu}/items/{item}/execute",
            post(menus::execute),
        )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().nest("/me/instances", inventory(Scope::Workspace))
}

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new()
        .nest("/instances", inventory(Scope::Admin))
        .route(
            "/instances",
            post(h::place).layer(DefaultBodyLimit::max(12 * 1024 * 1024 + 128 * 1024)),
        )
        .route(
            "/instances/placement",
            post(h::preview_placement).layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .route("/instances/{id}/suspend", post(h::suspend::<true>))
        .route("/instances/{id}/unsuspend", post(h::suspend::<false>))
        .route("/instances/{id}/allocation-name", put(h::rename_allocation))
        .route(
            "/blueprints",
            get(blueprints::list).post(blueprints::upload),
        )
        .route(
            "/blueprints/{id}",
            get(blueprints::preview)
                .put(blueprints::replace)
                .delete(blueprints::delete),
        )
        .route("/blueprints/{id}/download", get(blueprints::download))
        .route("/blueprints/editor/open", post(blueprints::editor::open))
        .route("/blueprints/editor/build", post(blueprints::editor::build))
        .route("/blueprints/{id}/editor", get(blueprints::editor::stored))
        .route("/blueprints/inspect", post(h::blueprint::inspect))
        .route(
            "/vnodes/{id}/instances",
            post(h::create).layer(DefaultBodyLimit::max(12 * 1024 * 1024 + 128 * 1024)),
        )
        .route("/vnodes/{id}/instances/import", post(h::import))
}

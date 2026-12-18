use super::blueprint;
use crate::{
    db::instances::menu_imports::Preview,
    extractors::{path::SnowflakePath, permissions::Member},
    response::{ApiError, ApiResponse},
    services::vnodes::instances::{Scope, menus::Targets},
    state::AppState,
};
use axum::{
    Extension,
    extract::{Query, Request, State},
};
use serde_json::{Value, json};

pub async fn inspect(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<Value>, ApiError> {
    state
        .services
        .vnodes
        .check_menu_manager(&actor, scope, id)
        .await?;
    blueprint::inspect_upload(request).await
}

pub async fn preview(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    Query(targets): Query<Targets>,
) -> Result<ApiResponse<Preview>, ApiError> {
    let preview = state
        .services
        .vnodes
        .menu_import_preview(&actor, scope, id, targets)
        .await?;
    Ok(ApiResponse::ok(preview))
}

pub async fn apply(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<Value>, ApiError> {
    let services = &state.services;
    services
        .vnodes
        .check_menu_manager(&actor, scope, id)
        .await?;
    let import = blueprint::menu_import(request, &actor, &services.blueprints).await?;
    let application_id = services
        .vnodes
        .import_menus(&actor, scope, id, import)
        .await?;
    Ok(ApiResponse::ok(json!({ "application_id": application_id })))
}

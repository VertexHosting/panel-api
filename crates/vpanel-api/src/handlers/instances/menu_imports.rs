use crate::{
    db::instances::menu_imports::MenuImportPreview,
    extractors::{path::SnowflakePath, permissions::Member},
    handlers::blueprints::upload,
    response::{ApiError, ApiResponse},
    services::instances::{InstanceScope, menus::MenuImportTargets},
    state::AppState,
};
use axum::{
    Extension,
    extract::{Query, Request, State},
};
use serde_json::{Value, json};

pub async fn inspect_menu_import(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<Value>, ApiError> {
    state
        .services
        .instances
        .check_menu_manager(&actor, scope, id)
        .await?;
    upload::inspect_upload(request).await
}

pub async fn preview_menu_import(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    Query(targets): Query<MenuImportTargets>,
) -> Result<ApiResponse<MenuImportPreview>, ApiError> {
    let preview = state
        .services
        .instances
        .preview_menu_import(&actor, scope, id, targets)
        .await?;
    Ok(ApiResponse::ok(preview))
}

pub async fn import_menus(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    request: Request,
) -> Result<ApiResponse<Value>, ApiError> {
    let services = &state.services;
    services
        .instances
        .check_menu_manager(&actor, scope, id)
        .await?;
    let import = upload::menu_import(request, &actor, &services.blueprints).await?;
    let application_id = services
        .instances
        .import_menus(&actor, scope, id, import)
        .await?;
    Ok(ApiResponse::ok(json!({ "application_id": application_id })))
}

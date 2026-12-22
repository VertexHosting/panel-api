use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    response::{ApiError, ApiResponse},
    services::instances::{
        InstanceScope,
        menus::{
            ExecuteMenuItemInput, Menu, MenuApplication, MenuDetails, MenuInput, MenuItemInput,
            MenuItemResponse, MenuItemValue,
        },
    },
    state::AppState,
};
use axum::{
    Extension,
    extract::{FromRequestParts, Path, Query, State, rejection::QueryRejection},
    http::request::Parts,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuTarget {
    application_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuPosition {
    position: i32,
}

pub struct MenuItemPath<const N: usize>([i64; N]);

impl<const N: usize> FromRequestParts<AppState> for MenuItemPath<N> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Path(values) = Path::<Vec<i64>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::BadRequest("Invalid menu path"))?;
        if values.iter().any(|id| *id <= 0) {
            return Err(ApiError::BadRequest("Invalid snowflake ID"));
        }
        Ok(Self(
            values
                .try_into()
                .map_err(|_| ApiError::BadRequest("Invalid menu path"))?,
        ))
    }
}

pub async fn list_menus(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    query: Result<Query<MenuTarget>, QueryRejection>,
) -> Result<ApiResponse<Vec<Menu>>, ApiError> {
    let Query(target) = query.map_err(|_| ApiError::BadRequest("Invalid menu target"))?;
    let data = state
        .services
        .instances
        .list_menus(&actor, scope, id, target.application_id.as_deref())
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn list_menu_applications(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<MenuApplication>>, ApiError> {
    let data = state
        .services
        .instances
        .list_menu_applications(&actor, scope, id)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn create_menu(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    SnowflakePath(id): SnowflakePath,
    query: Result<Query<MenuTarget>, QueryRejection>,
    Json(input): Json<MenuInput>,
) -> Result<ApiResponse<Menu>, ApiError> {
    let Query(target) = query.map_err(|_| ApiError::BadRequest("Invalid menu target"))?;
    let data = state
        .services
        .instances
        .create_menu(&actor, scope, id, target.application_id.as_deref(), input)
        .await?;
    Ok(ApiResponse::created(data))
}

pub async fn get_menu(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu]): MenuItemPath<2>,
) -> Result<ApiResponse<MenuDetails>, ApiError> {
    let data = state
        .services
        .instances
        .get_menu(&actor, scope, id, menu)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn update_menu(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu]): MenuItemPath<2>,
    Json(input): Json<MenuInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .update_menu(&actor, scope, id, menu, input)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete_menu(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu]): MenuItemPath<2>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .delete_menu(&actor, scope, id, menu)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn move_menu(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu]): MenuItemPath<2>,
    Json(input): Json<MenuPosition>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .move_menu(&actor, scope, id, menu, input.position)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn read_menu_values(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu]): MenuItemPath<2>,
) -> Result<ApiResponse<Vec<MenuItemValue>>, ApiError> {
    let data = state
        .services
        .instances
        .read_menu_values(&actor, scope, id, menu)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn create_menu_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu]): MenuItemPath<2>,
    Json(input): Json<MenuItemInput>,
) -> Result<ApiResponse<MenuItemResponse>, ApiError> {
    let data = state
        .services
        .instances
        .create_menu_item(&actor, scope, id, menu, input)
        .await?;
    Ok(ApiResponse::created(data))
}

pub async fn update_menu_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu, item]): MenuItemPath<3>,
    Json(input): Json<MenuItemInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .update_menu_item(&actor, scope, id, menu, item, input)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete_menu_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu, item]): MenuItemPath<3>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .delete_menu_item(&actor, scope, id, menu, item)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn move_menu_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu, item]): MenuItemPath<3>,
    Json(input): Json<MenuPosition>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .instances
        .move_menu_item(&actor, scope, id, menu, item, input.position)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn get_menu_item_script(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu, item]): MenuItemPath<3>,
) -> Result<ApiResponse<Option<String>>, ApiError> {
    let data = state
        .services
        .instances
        .get_menu_item_script(&actor, scope, id, menu, item)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn execute_menu_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<InstanceScope>,
    MenuItemPath([id, menu, item]): MenuItemPath<3>,
    Json(input): Json<ExecuteMenuItemInput>,
) -> Result<ApiResponse<MenuItemValue>, ApiError> {
    let data = state
        .services
        .instances
        .execute_menu_item(&actor, scope, id, menu, item, input)
        .await?;
    Ok(ApiResponse::ok(data))
}

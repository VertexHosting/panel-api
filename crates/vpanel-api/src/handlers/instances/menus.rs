use crate::{
    extractors::{json::Json, path::SnowflakePath, permissions::Member},
    response::{ApiError, ApiResponse},
    services::vnodes::instances::{
        Scope,
        menus::{Application, Execute, Item, ItemInput, Menu, MenuDetails, MenuInput, Reading},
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
pub struct Target {
    application_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    position: i32,
}

pub struct Ids<const N: usize>([i64; N]);

impl<const N: usize> FromRequestParts<AppState> for Ids<N> {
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

pub async fn list(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    query: Result<Query<Target>, QueryRejection>,
) -> Result<ApiResponse<Vec<Menu>>, ApiError> {
    let Query(target) = query.map_err(|_| ApiError::BadRequest("Invalid menu target"))?;
    let data = state
        .services
        .vnodes
        .list_menus(&actor, scope, id, target.application_id.as_deref())
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn applications(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<Application>>, ApiError> {
    let data = state
        .services
        .vnodes
        .menu_applications(&actor, scope, id)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn create(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    SnowflakePath(id): SnowflakePath,
    query: Result<Query<Target>, QueryRejection>,
    Json(input): Json<MenuInput>,
) -> Result<ApiResponse<Menu>, ApiError> {
    let Query(target) = query.map_err(|_| ApiError::BadRequest("Invalid menu target"))?;
    let data = state
        .services
        .vnodes
        .create_menu(&actor, scope, id, target.application_id.as_deref(), input)
        .await?;
    Ok(ApiResponse::created(data))
}

pub async fn get(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu]): Ids<2>,
) -> Result<ApiResponse<MenuDetails>, ApiError> {
    let data = state
        .services
        .vnodes
        .get_menu(&actor, scope, id, menu)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn update(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu]): Ids<2>,
    Json(input): Json<MenuInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .update_menu(&actor, scope, id, menu, input)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu]): Ids<2>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .delete_menu(&actor, scope, id, menu)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn reorder(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu]): Ids<2>,
    Json(input): Json<Position>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .move_menu(&actor, scope, id, menu, input.position)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn values(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu]): Ids<2>,
) -> Result<ApiResponse<Vec<Reading>>, ApiError> {
    let data = state
        .services
        .vnodes
        .menu_values(&actor, scope, id, menu)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn create_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu]): Ids<2>,
    Json(input): Json<ItemInput>,
) -> Result<ApiResponse<Item>, ApiError> {
    let data = state
        .services
        .vnodes
        .create_menu_item(&actor, scope, id, menu, input)
        .await?;
    Ok(ApiResponse::created(data))
}

pub async fn update_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu, item]): Ids<3>,
    Json(input): Json<ItemInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .update_menu_item(&actor, scope, id, menu, item, input)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu, item]): Ids<3>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .delete_menu_item(&actor, scope, id, menu, item)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn reorder_item(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu, item]): Ids<3>,
    Json(input): Json<Position>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .vnodes
        .move_menu_item(&actor, scope, id, menu, item, input.position)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn script(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu, item]): Ids<3>,
) -> Result<ApiResponse<Option<String>>, ApiError> {
    let data = state
        .services
        .vnodes
        .menu_item_script(&actor, scope, id, menu, item)
        .await?;
    Ok(ApiResponse::ok(data))
}

pub async fn execute(
    State(state): State<AppState>,
    Member(actor): Member,
    Extension(scope): Extension<Scope>,
    Ids([id, menu, item]): Ids<3>,
    Json(input): Json<Execute>,
) -> Result<ApiResponse<Reading>, ApiError> {
    let data = state
        .services
        .vnodes
        .execute_menu_item(&actor, scope, id, menu, item, input)
        .await?;
    Ok(ApiResponse::ok(data))
}

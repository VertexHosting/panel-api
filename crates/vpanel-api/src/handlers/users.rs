use crate::{
    db::users::{Account, DirectoryUser},
    extractors::{
        json::Json,
        pagination::MemberSearch,
        path::SnowflakePath,
        permissions::{Member, Require},
    },
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::users::{CreateUserInput, UpdateUserInput, UserDetails, UserMailResult},
    state::AppState,
};
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct UserPage<T> {
    users: Vec<T>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserSearch {
    q: Option<String>,
    limit: Option<i64>,
    role_id: Option<i64>,
}

type Viewer = Require<{ Permission::UsersView as u16 }>;

type Session = super::sessions::SessionResponse;

#[derive(Deserialize)]
pub struct DeleteUserQuery {
    #[serde(default)]
    pub soft_delete: bool,
}

pub async fn list_users(
    State(state): State<AppState>,
    _access: Require<{ Permission::UsersView as u16 }>,
    input: Result<Query<MemberSearch>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<UserPage<Account>>, ApiError> {
    let Query(input) = input.map_err(|_| ApiError::BadRequest("Invalid user search"))?;
    let (pagination, search) = input.parse()?;
    let mut users = state
        .services
        .users
        .list_users(pagination.before, pagination.limit + 1, search)
        .await?;
    let more = users.len() as i64 > pagination.limit;
    users.truncate(pagination.limit as usize);
    let next_cursor = if more {
        users.last().map(|user| user.id.to_string())
    } else {
        None
    };
    Ok(ApiResponse::ok(UserPage { users, next_cursor }))
}

pub async fn search_users(
    State(state): State<AppState>,
    Member(actor): Member,
    input: Result<Query<UserSearch>, axum::extract::rejection::QueryRejection>,
) -> Result<ApiResponse<UserPage<DirectoryUser>>, ApiError> {
    let extension_manager = actor.require(Permission::UsersView).is_ok()
        && actor.require(Permission::ExtensionsView).is_ok()
        && actor.require(Permission::ExtensionsManage).is_ok();
    if !extension_manager && actor.require(Permission::RolesAssign).is_err() {
        actor.require(Permission::InstancesView)?;
        actor.require(Permission::InstancesAssign)?;
    }
    let Query(input) = input.map_err(|_| ApiError::BadRequest("Invalid user lookup query"))?;
    let query = match input.q.as_deref() {
        Some(value) => {
            let query = value.trim().trim_start_matches('@');
            if !(2..=254).contains(&query.chars().count()) {
                return Err(ApiError::BadRequest(
                    "Search must contain between 2 and 254 characters",
                ));
            }
            query
        }
        None => {
            actor.require(Permission::UsersView)?;
            ""
        }
    };
    if let Some(role_id) = input.role_id {
        actor.require(Permission::RolesViewMembers)?;
        if role_id <= 0 {
            return Err(ApiError::BadRequest("Invalid role ID"));
        }
    }
    let limit = input.limit.unwrap_or(10);
    if !(1..=20).contains(&limit) {
        return Err(ApiError::BadRequest("limit must be between 1 and 20"));
    }
    let users = state
        .services
        .users
        .search_users(query, limit, input.role_id)
        .await?;
    Ok(ApiResponse::ok(UserPage {
        users,
        next_cursor: None,
    }))
}

pub async fn get_user(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<UserDetails>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.users.get_user(&viewer.actor, id).await?,
    ))
}

pub async fn create_user(
    State(state): State<AppState>,
    viewer: Viewer,
    Json(input): Json<CreateUserInput>,
) -> Result<ApiResponse<UserMailResult>, ApiError> {
    viewer.actor.require(Permission::UsersCreate)?;
    Ok(ApiResponse::created(
        state
            .services
            .users
            .create_user(&viewer.actor.principal, input)
            .await?,
    ))
}

pub async fn update_user(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<UpdateUserInput>,
) -> Result<ApiResponse<UserMailResult>, ApiError> {
    Ok(ApiResponse::ok(
        state
            .services
            .users
            .update_user(&viewer.actor.principal, id, input)
            .await?,
    ))
}

pub async fn send_user_account_link(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<UserMailResult>, ApiError> {
    viewer.actor.require(Permission::UsersSendReset)?;
    Ok(ApiResponse::ok(
        state
            .services
            .users
            .send_user_account_link(&viewer.actor.principal, id)
            .await?,
    ))
}

pub async fn enable_user(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .users
        .set_user_disabled(&viewer.actor.principal, id, false)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn disable_user(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .users
        .set_user_disabled(&viewer.actor.principal, id, true)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete_user(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
    Query(params): Query<DeleteUserQuery>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .users
        .delete_user(&viewer.actor.principal, id, params.soft_delete)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn list_user_sessions(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<Vec<Session>>, ApiError> {
    let principal = &viewer.actor.principal;
    let sessions = state
        .services
        .users
        .list_user_sessions(principal, id)
        .await?;
    let current_id = principal.session()?.session_id;
    Ok(ApiResponse::ok(
        sessions
            .into_iter()
            .map(|session| Session::new(session, current_id))
            .collect(),
    ))
}

pub async fn revoke_all_user_sessions(
    State(state): State<AppState>,
    viewer: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .users
        .revoke_user_session(&viewer.actor.principal, id, None)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn revoke_user_session(
    State(state): State<AppState>,
    viewer: Viewer,
    path: Result<axum::extract::Path<(i64, i64)>, axum::extract::rejection::PathRejection>,
) -> Result<ApiResponse<()>, ApiError> {
    let axum::extract::Path((id, session)) =
        path.map_err(|_| ApiError::BadRequest("Invalid account or session ID"))?;
    if id <= 0 || session <= 0 {
        return Err(ApiError::BadRequest("Invalid account or session ID"));
    }
    state
        .services
        .users
        .revoke_user_session(&viewer.actor.principal, id, Some(session))
        .await?;
    Ok(ApiResponse::ok(()))
}

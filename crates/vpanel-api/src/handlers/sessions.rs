use crate::{
    extractors::{authentication::Authenticated, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct SessionResponse {
    id: String,
    current: bool,
    created_from_ip: Option<String>,
    created_from_user_agent: Option<String>,
    last_used_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

impl SessionResponse {
    pub(super) fn new(session: crate::services::sessions::Session, current_id: i64) -> Self {
        Self {
            id: session.id.to_string(),
            current: session.id == current_id,
            created_from_ip: session.created_from_ip,
            created_from_user_agent: session.created_from_user_agent,
            last_used_at: session.last_used_at,
            created_at: session.created_at,
            expires_at: session.expires_at,
        }
    }
}

pub async fn list_sessions(
    State(state): State<AppState>,
    access: Require<{ Permission::SessionsViewOwn as u16 }>,
) -> Result<ApiResponse<Vec<SessionResponse>>, ApiError> {
    let sessions = state
        .services
        .sessions
        .list_sessions(&access.actor.principal)
        .await?;

    let current_id = access.actor.principal.session()?.session_id;
    let output = sessions
        .into_iter()
        .map(|session| SessionResponse::new(session, current_id))
        .collect();

    Ok(ApiResponse::ok(output))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    access: Require<{ Permission::SessionsRevokeOwn as u16 }>,
    SnowflakePath(session_id): SnowflakePath,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .sessions
        .revoke_session(&access.actor.principal, session_id)
        .await?;

    Ok(ApiResponse::ok("Session revoked"))
}

pub async fn revoke_all_sessions(
    State(state): State<AppState>,
    access: Require<{ Permission::SessionsRevokeAllOwn as u16 }>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .sessions
        .revoke_all_sessions(&access.actor.principal)
        .await?;

    Ok(ApiResponse::ok("All sessions revoked"))
}

pub async fn logout(
    State(state): State<AppState>,
    Authenticated(login): Authenticated,
) -> Result<ApiResponse<&'static str>, ApiError> {
    use crate::services::sessions::{Login, Principal};
    let Login::User(user) = login else {
        return Err(ApiError::Unauthorized);
    };
    state
        .services
        .sessions
        .revoke_session(&Principal::User(user.principal), user.principal.session_id)
        .await?;

    Ok(ApiResponse::ok("Logged out"))
}

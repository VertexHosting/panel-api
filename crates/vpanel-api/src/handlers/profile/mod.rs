mod credentials;
mod update;

use crate::{
    extractors::permissions::Require,
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::profile::User,
    state::AppState,
};
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::Serialize;

pub use self::{
    credentials::{change_email, change_password, delete},
    update::update,
};

#[derive(Serialize)]
pub struct Output {
    id: String,
    username: String,
    name: String,
    email: String,
    email_verified_at: Option<DateTime<Utc>>,
    accepted_tos_version: Option<String>,
    accepted_tos_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<User> for Output {
    fn from(user: User) -> Self {
        Self {
            id: user.id.to_string(),
            username: user.username,
            name: user.name,
            email: user.email,
            email_verified_at: user.email_verified_at,
            accepted_tos_version: user.accepted_tos_version,
            accepted_tos_at: user.accepted_tos_at,
            created_at: user.created_at,
            updated_at: user.updated_at,
        }
    }
}

pub async fn get(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileView as u16 }>,
) -> Result<ApiResponse<Output>, ApiError> {
    let user = state.services.profile.get(&access.actor.principal).await?;

    Ok(ApiResponse::ok(user.into()))
}

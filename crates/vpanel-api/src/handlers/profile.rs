use crate::{
    db::panel_config::Appearance,
    extractors::{
        json::Json,
        permissions::{Member, Require},
    },
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::profile::{AppearancePreference, UpdateProfileInput, User},
    state::AppState,
};
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct ProfileResponse {
    id: String,
    username: String,
    name: String,
    email: String,
    email_verified_at: Option<DateTime<Utc>>,
    accepted_tos_version: Option<String>,
    accepted_tos_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    use_gravatar: bool,
    profile_picture_url: Option<String>,
    appearance: Option<Appearance>,
    theme_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateProfileRequest {
    username: Option<String>,
    name: Option<String>,
    use_gravatar: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeEmailRequest {
    email: String,
    current_password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteProfileRequest {
    current_password: String,
}

impl From<User> for ProfileResponse {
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
            use_gravatar: user.use_gravatar,
            profile_picture_url: user.profile_picture_url,
            appearance: user.appearance,
            theme_id: user.theme_id.map(|id| id.to_string()),
        }
    }
}

pub async fn get_profile(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileView as u16 }>,
) -> Result<ApiResponse<ProfileResponse>, ApiError> {
    let user = state
        .services
        .profile
        .get_profile(&access.actor.principal)
        .await?;

    Ok(ApiResponse::ok(user.into()))
}

pub async fn update_profile(
    State(state): State<AppState>,
    Member(actor): Member,
    Json(input): Json<UpdateProfileRequest>,
) -> Result<ApiResponse<ProfileResponse>, ApiError> {
    if input.username.is_some() {
        actor.require(Permission::ProfileUpdateUsername)?;
    }

    if input.name.is_some() || input.use_gravatar.is_some() {
        actor.require(Permission::ProfileUpdateName)?;
    }

    state
        .services
        .rate_limits
        .check(
            "profile-update",
            &actor.principal.session()?.user_id.to_string(),
            30,
            60,
        )
        .await?;

    let user = state
        .services
        .profile
        .update_profile(
            &actor.principal,
            UpdateProfileInput {
                username: input.username,
                name: input.name,
                use_gravatar: input.use_gravatar,
            },
        )
        .await?;

    Ok(ApiResponse::ok(user.into()))
}

pub async fn update_appearance(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileView as u16 }>,
    Json(preference): Json<AppearancePreference>,
) -> Result<ApiResponse<ProfileResponse>, ApiError> {
    let principal = &access.actor.principal;
    state
        .services
        .rate_limits
        .check(
            "profile-appearance",
            &principal.session()?.user_id.to_string(),
            60,
            60,
        )
        .await?;
    let user = state
        .services
        .profile
        .update_appearance(principal, preference)
        .await?;
    Ok(ApiResponse::ok(user.into()))
}

pub async fn change_password(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileChangePassword as u16 }>,
    Json(input): Json<ChangePasswordRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .profile
        .change_password(
            &access.actor.principal,
            input.current_password,
            input.new_password,
        )
        .await?;

    Ok(ApiResponse::ok("Password changed; sign in again"))
}

pub async fn request_email_change(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileChangeEmail as u16 }>,
    Json(input): Json<ChangeEmailRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .auth
        .request_email_change(&access.actor.principal, input.email, input.current_password)
        .await?;

    Ok(ApiResponse::accepted(
        "Check the new email address for confirmation instructions",
    ))
}

pub async fn delete_profile(
    State(state): State<AppState>,
    access: Require<{ Permission::ProfileDelete as u16 }>,
    Json(input): Json<DeleteProfileRequest>,
) -> Result<ApiResponse<&'static str>, ApiError> {
    state
        .services
        .profile
        .delete_profile(&access.actor.principal, input.current_password)
        .await?;

    Ok(ApiResponse::ok("Account deleted"))
}

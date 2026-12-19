use crate::{
    db::panel_config::{Preset, PublicConfig},
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::{
        panel_config::{Action, Input},
        panel_settings::{Output, Update},
    },
    state::AppState,
};
use axum::extract::State;

type Viewer = Require<{ Permission::PanelConfigView as u16 }>;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmtpCheck {
    revision: String,
}

pub async fn check_smtp(
    State(state): State<AppState>,
    user: Viewer,
    Json(input): Json<SmtpCheck>,
) -> Result<ApiResponse<()>, ApiError> {
    user.actor.require(Permission::PanelConfigSmtp)?;
    state
        .services
        .limits
        .check(
            "smtp-check",
            &user.actor.principal.session()?.user_id.to_string(),
            5,
            60,
        )
        .await?;
    state
        .services
        .panel_settings
        .check_smtp(&input.revision)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn settings(
    State(state): State<AppState>,
    _: Viewer,
) -> Result<ApiResponse<Output>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.panel_settings.current().await?,
    ))
}

pub async fn update_settings(
    State(state): State<AppState>,
    user: Viewer,
    Json(input): Json<Update>,
) -> Result<ApiResponse<Output>, ApiError> {
    let updated = state
        .services
        .panel_settings
        .update(&user.actor.principal, input)
        .await?;
    Ok(ApiResponse::ok(updated))
}

pub async fn current(State(state): State<AppState>) -> Result<ApiResponse<PublicConfig>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.panel_config.current().await?,
    ))
}

pub async fn list(
    State(state): State<AppState>,
    _: Viewer,
) -> Result<ApiResponse<Vec<Preset>>, ApiError> {
    Ok(ApiResponse::ok(state.services.panel_config.list().await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: Viewer,
    Json(input): Json<Input>,
) -> Result<ApiResponse<String>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .panel_config
            .create(&user.actor.principal, input)
            .await?,
    ))
}

pub async fn update(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<Input>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .panel_config
        .change(&user.actor.principal, id, Action::Update(input))
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn activate(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .panel_config
        .change(&user.actor.principal, id, Action::Activate)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .panel_config
        .change(&user.actor.principal, id, Action::Delete)
        .await?;
    Ok(ApiResponse::ok(()))
}

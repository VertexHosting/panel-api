use crate::{
    db::panel_config::{Preset, PublicConfig},
    extractors::{json::Json, path::SnowflakePath, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::panel_config::{ConfigPresetAction, ConfigPresetInput},
    state::AppState,
};
use axum::extract::State;

type Viewer = Require<{ Permission::PanelConfigView as u16 }>;

pub async fn get_panel_config(
    State(state): State<AppState>,
) -> Result<ApiResponse<PublicConfig>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.panel_config.get_panel_config().await?,
    ))
}

pub async fn list_config_presets(
    State(state): State<AppState>,
    _: Viewer,
) -> Result<ApiResponse<Vec<Preset>>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.panel_config.list_config_presets().await?,
    ))
}

pub async fn create_config_preset(
    State(state): State<AppState>,
    user: Viewer,
    Json(input): Json<ConfigPresetInput>,
) -> Result<ApiResponse<String>, ApiError> {
    Ok(ApiResponse::created(
        state
            .services
            .panel_config
            .create_config_preset(&user.actor.principal, input)
            .await?,
    ))
}

pub async fn update_config_preset(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
    Json(input): Json<ConfigPresetInput>,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .panel_config
        .change_config_preset(&user.actor.principal, id, ConfigPresetAction::Update(input))
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn activate_config_preset(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .panel_config
        .change_config_preset(&user.actor.principal, id, ConfigPresetAction::Activate)
        .await?;
    Ok(ApiResponse::ok(()))
}

pub async fn delete_config_preset(
    State(state): State<AppState>,
    user: Viewer,
    SnowflakePath(id): SnowflakePath,
) -> Result<ApiResponse<()>, ApiError> {
    state
        .services
        .panel_config
        .change_config_preset(&user.actor.principal, id, ConfigPresetAction::Delete)
        .await?;
    Ok(ApiResponse::ok(()))
}

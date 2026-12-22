use crate::{
    extractors::{json::Json, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::panel_settings::{PanelSettingsResponse, UpdatePanelSettingsInput},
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
        .rate_limits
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

pub async fn get_panel_settings(
    State(state): State<AppState>,
    _: Viewer,
) -> Result<ApiResponse<PanelSettingsResponse>, ApiError> {
    Ok(ApiResponse::ok(
        state.services.panel_settings.get_panel_settings().await?,
    ))
}

pub async fn update_panel_settings(
    State(state): State<AppState>,
    user: Viewer,
    Json(input): Json<UpdatePanelSettingsInput>,
) -> Result<ApiResponse<PanelSettingsResponse>, ApiError> {
    let updated = state
        .services
        .panel_settings
        .update_panel_settings(&user.actor.principal, input)
        .await?;
    Ok(ApiResponse::ok(updated))
}

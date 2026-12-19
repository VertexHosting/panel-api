use super::Output;
use crate::{
    extractors::{json::Json, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    security::secret::SecretString,
    services::vnodes::create,
    state::AppState,
    types::id::Snowflake,
};
use axum::extract::State;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    accepts_deployments: Option<bool>,
    location_id: Snowflake,
    label: String,
    description: Option<String>,
    endpoint: String,
    api_token: SecretString,
    #[serde(default)]
    maintenance_mode: bool,
    #[serde(default)]
    load_offset: i16,
}

pub async fn create(
    State(state): State<AppState>,
    access: Require<{ Permission::VNodesCreate as u16 }>,
    Json(input): Json<Input>,
) -> Result<ApiResponse<Output>, ApiError> {
    let node = state
        .services
        .vnodes
        .create(
            &access.actor.principal,
            create::Input {
                location_id: input.location_id.0,
                label: input.label,
                description: input.description,
                endpoint: input.endpoint,
                api_token: input.api_token,
                maintenance_mode: input.maintenance_mode,
                load_offset: input.load_offset,
                accepts_deployments: input.accepts_deployments.unwrap_or(true),
            },
        )
        .await?;

    Ok(ApiResponse::created(node.into()))
}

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
    location_id: Snowflake,
    label: String,
    description: Option<String>,
    endpoint: String,
    api_token: SecretString,
    #[serde(default)]
    maintenance_mode: bool,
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
            },
        )
        .await?;

    Ok(ApiResponse::created(node.into()))
}

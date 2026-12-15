use crate::{
    extractors::{pagination::Pagination, permissions::Require},
    permissions::{Permission, catalog},
    response::{ApiError, ApiResponse},
    state::AppState,
};
use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
pub struct AuditRecord {
    id: String,
    actor_id: Option<String>,
    target_user_id: Option<String>,
    role_id: Option<String>,
    action: String,
    metadata: Value,
    created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct AuditOutput {
    events: Vec<AuditRecord>,
    next_cursor: Option<String>,
}

pub async fn catalog(
    _access: Require<{ Permission::PermissionsViewCatalog as u16 }>,
) -> ApiResponse<Vec<catalog::Output>> {
    ApiResponse::ok(
        catalog::ALL
            .iter()
            .map(catalog::Definition::output)
            .collect(),
    )
}

pub async fn audit_log(
    State(state): State<AppState>,
    _access: Require<{ Permission::AuditLogView as u16 }>,
    pagination: Pagination,
) -> Result<ApiResponse<AuditOutput>, ApiError> {
    let events = state
        .services
        .roles
        .audit_log(pagination.before, pagination.limit + 1)
        .await?;
    let more = events.len() as i64 > pagination.limit;
    let mut output = Vec::new();

    for event in events.into_iter().take(pagination.limit as usize) {
        let metadata =
            serde_json::from_str(&event.metadata).map_err(crate::services::access::Error::from)?;

        output.push(AuditRecord {
            id: event.id.to_string(),
            actor_id: event.actor_id.map(|id| id.to_string()),
            target_user_id: event.target_user_id.map(|id| id.to_string()),
            role_id: event.role_id.map(|id| id.to_string()),
            action: event.action,
            metadata,
            created_at: event.created_at,
        });
    }

    let next_cursor = if more {
        output.last().map(|event| event.id.clone())
    } else {
        None
    };

    Ok(ApiResponse::ok(AuditOutput {
        events: output,
        next_cursor,
    }))
}

use crate::{
    db::audit::Profile,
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
    actor: Option<Profile>,
    target_user: Option<Profile>,
    role_name: Option<String>,
    panel_key_name: Option<String>,
    instance_name: Option<String>,
    vnode_label: Option<String>,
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
    access: Require<{ Permission::AuditLogView as u16 }>,
    pagination: Pagination,
) -> Result<ApiResponse<AuditOutput>, ApiError> {
    let events = state
        .services
        .roles
        .audit_log(pagination.before, pagination.limit + 1)
        .await?;
    let more = events.len() as i64 > pagination.limit;
    let mut output = Vec::new();
    // The audit permission covers historical records. Live directory and
    // inventory lookups still require the corresponding read permissions.
    let may = |permission| access.actor.access.effective.contains(permission);
    let viewer = access.actor.principal.user_id().map(|id| id.to_string());
    let visible =
        |profile: &Profile| may(Permission::UsersView) || viewer.as_ref() == Some(&profile.user_id);

    for event in events.into_iter().take(pagination.limit as usize) {
        output.push(AuditRecord {
            id: event.id.to_string(),
            actor_id: event.actor_id.map(|id| id.to_string()),
            target_user_id: event.target_user_id.map(|id| id.to_string()),
            role_id: event.role_id.map(|id| id.to_string()),
            actor: event.actor.map(|p| p.0).filter(visible),
            target_user: event.target_user.map(|p| p.0).filter(visible),
            role_name: event.role_name.filter(|_| may(Permission::RolesView)),
            panel_key_name: event
                .panel_key_name
                .filter(|_| may(Permission::PanelApiKeysView)),
            instance_name: event
                .instance_name
                .filter(|_| may(Permission::InstancesView)),
            vnode_label: event.vnode_label.filter(|_| may(Permission::VNodesView)),
            action: event.action,
            metadata: event.metadata,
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

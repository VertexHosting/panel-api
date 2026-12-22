use crate::{
    extractors::{pagination::Pagination, permissions::Require},
    permissions::Permission,
    response::{ApiError, ApiResponse},
    services::audit::AuditPage,
    state::AppState,
};
use axum::extract::State;

pub async fn list_audit_events(
    State(state): State<AppState>,
    access: Require<{ Permission::AuditLogView as u16 }>,
    pagination: Pagination,
) -> Result<ApiResponse<AuditPage>, ApiError> {
    let page = state
        .services
        .audit
        .list_audit_events(&access.actor, pagination.before, pagination.limit)
        .await?;
    Ok(ApiResponse::ok(page))
}

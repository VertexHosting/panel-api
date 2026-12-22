use crate::{handlers::audit, state::AppState};
use axum::{Router, routing::get};

pub(super) fn admin_routes() -> Router<AppState> {
    Router::new().route("/access/audit-log", get(audit::list_audit_events))
}

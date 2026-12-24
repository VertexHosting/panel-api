use crate::{
    config::mail,
    db::{audit, panel_settings},
    error::{AppError, Result},
    services::ids::IdService,
};
use serde_json::json;
use sqlx::PgPool;

/// Local recovery when the configured browser origin is no longer reachable.
pub async fn set_frontend_url(pool: &PgPool, ids: &IdService, value: &str) -> Result<()> {
    let url = mail::frontend(value).map_err(AppError::Configuration)?;
    let mut tx = pool.begin().await.map_err(AppError::Database)?;
    let mut settings = panel_settings::get_panel_settings(&mut *tx)
        .await
        .map_err(AppError::Database)?;
    crate::services::extensions::hosting::check_separation(
        &url,
        settings.extension_origin.as_deref(),
    )
    .map_err(AppError::Configuration)?;
    settings.frontend_url = url.to_string();

    panel_settings::update_panel_settings(&mut tx, &settings)
        .await
        .map_err(AppError::Database)?
        .ok_or(AppError::Configuration(
            "Settings changed. Retry the command.",
        ))?;

    crate::services::audit::AuditService::record_audit_event(
        ids,
        &mut tx,
        audit::Event {
            id: ids.next()?,
            actor_id: None,
            target_user_id: None,
            role_id: None,
            action: "panel_settings.updated",
            metadata: json!({
                "source": "local_cli",
                "resource": "panel_settings",
                "resource_id": settings.id.to_string(),
                "details": {"fields": ["frontend_url"]},
            }),
        },
    )
    .await
    .map_err(crate::services::context::ServiceError::from)?;
    tx.commit().await.map_err(AppError::Database)?;

    tracing::info!("Frontend URL updated");
    Ok(())
}

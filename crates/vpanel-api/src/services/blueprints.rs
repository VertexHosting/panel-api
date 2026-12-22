mod package;

use super::{
    context::{AuditEvent, ServiceContext, ServiceError},
    sessions::Principal,
};
use crate::{
    db::blueprints::{self, BlueprintFile, BlueprintSummary},
    permissions::Permission,
};
use serde_json::json;
use vertex_blueprint::Blueprint;

pub const MAX_PACKAGE_BYTES: u64 = 10_000_000;

#[derive(Clone)]
pub struct BlueprintService {
    context: ServiceContext,
}

impl BlueprintService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list_blueprints(
        &self,
        before: Option<i64>,
        limit: i64,
        search: &str,
    ) -> Result<Vec<BlueprintSummary>, ServiceError> {
        Ok(blueprints::list_blueprints(self.context.pool(), before, limit, search).await?)
    }

    pub async fn get_blueprint_file(&self, id: i64) -> Result<BlueprintFile, ServiceError> {
        blueprints::get_blueprint_file(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("Blueprint not found"))
    }

    pub async fn upload_blueprint(
        &self,
        principal: &Principal,
        info: &Blueprint,
        filename: &str,
        package: &[u8],
    ) -> Result<BlueprintSummary, ServiceError> {
        let id = self.context.next_id()?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::BlueprintsUpload)
            .await?;
        actor.require(Permission::BlueprintsView)?;

        let item =
            blueprints::insert_blueprint(&mut tx, id, principal.user_id(), info, filename, package)
                .await?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *principal,
                    resource: "blueprint",
                    resource_id: id,
                    action: "blueprint.uploaded",
                    details: json!(item),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn replace_blueprint(
        &self,
        principal: &Principal,
        id: i64,
        expected_sha256: &str,
        info: &Blueprint,
        filename: &str,
        package: &[u8],
    ) -> Result<BlueprintSummary, ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::BlueprintsUpdate)
            .await?;
        actor.require(Permission::BlueprintsView)?;
        actor.require(Permission::BlueprintsUpload)?;
        actor.require(Permission::BlueprintsDownload)?;

        let item =
            blueprints::replace_blueprint(&mut tx, id, expected_sha256, info, filename, package)
                .await?
                .ok_or(ServiceError::Conflict(
                    "This package changed or was deleted. Reopen it or save a new copy.",
                ))?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *principal,
                    resource: "blueprint",
                    resource_id: id,
                    action: "blueprint.replaced",
                    details: json!({"previous_sha256":expected_sha256, "package":item}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn delete_blueprint(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::BlueprintsDelete)
            .await?;
        actor.require(Permission::BlueprintsView)?;
        let item = blueprints::delete_blueprint(&mut tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Blueprint not found"))?;

        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *principal,
                    resource: "blueprint",
                    resource_id: id,
                    action: "blueprint.deleted",
                    details: json!(item),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

use super::{
    inventory::{Change, Error, InventoryService},
    sessions::Principal,
};
use crate::{
    db::blueprints::{self, File, Summary},
    permissions::Permission,
};
use serde_json::json;
use vertex_blueprint::Blueprint;

pub const MAX_PACKAGE_BYTES: u64 = 10_000_000;

#[derive(Clone)]
pub struct BlueprintService {
    inventory: InventoryService,
}

impl BlueprintService {
    pub fn new(inventory: InventoryService) -> Self {
        Self { inventory }
    }

    pub async fn list(
        &self,
        before: Option<i64>,
        limit: i64,
        search: &str,
    ) -> Result<Vec<Summary>, Error> {
        Ok(blueprints::list(self.inventory.pool(), before, limit, search).await?)
    }

    pub async fn file(&self, id: i64) -> Result<File, Error> {
        blueprints::file(self.inventory.pool(), id)
            .await?
            .ok_or(Error::NotFound("Blueprint not found"))
    }

    pub async fn save(
        &self,
        principal: &Principal,
        info: &Blueprint,
        filename: &str,
        package: &[u8],
    ) -> Result<Summary, Error> {
        let id = self.inventory.next_id()?;
        let (mut tx, actor) = self
            .inventory
            .begin(principal, Permission::BlueprintsUpload)
            .await?;
        actor.require(Permission::BlueprintsView)?;

        let item =
            blueprints::insert(&mut tx, id, principal.user_id, info, filename, package).await?;
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: principal.user_id,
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

    pub async fn replace(
        &self,
        principal: &Principal,
        id: i64,
        expected_sha256: &str,
        info: &Blueprint,
        filename: &str,
        package: &[u8],
    ) -> Result<Summary, Error> {
        let (mut tx, actor) = self
            .inventory
            .begin(principal, Permission::BlueprintsUpdate)
            .await?;
        actor.require(Permission::BlueprintsView)?;
        actor.require(Permission::BlueprintsUpload)?;
        actor.require(Permission::BlueprintsDownload)?;

        let item = blueprints::replace(&mut tx, id, expected_sha256, info, filename, package)
            .await?
            .ok_or(Error::Conflict(
                "This package changed or was deleted. Reopen it or save a new copy.",
            ))?;
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: principal.user_id,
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

    pub async fn delete(&self, principal: &Principal, id: i64) -> Result<(), Error> {
        let (mut tx, actor) = self
            .inventory
            .begin(principal, Permission::BlueprintsDelete)
            .await?;
        actor.require(Permission::BlueprintsView)?;
        let item = blueprints::delete(&mut tx, id)
            .await?
            .ok_or(Error::NotFound("Blueprint not found"))?;

        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: principal.user_id,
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

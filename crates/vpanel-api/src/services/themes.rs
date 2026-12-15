use super::{
    inventory::{Change, Error, InventoryService},
    sessions::Principal,
};
use crate::{
    db::themes::{self, Asset, File, Summary},
    permissions::Permission,
};
use serde_json::json;
use vertex_theme::Theme;

pub struct ThemeService {
    inventory: InventoryService,
}

impl ThemeService {
    pub fn new(inventory: InventoryService) -> Self {
        Self { inventory }
    }

    pub async fn list(&self) -> Result<Vec<Summary>, Error> {
        Ok(themes::list(self.inventory.pool()).await?)
    }

    pub async fn file(&self, id: i64) -> Result<File, Error> {
        themes::file(self.inventory.pool(), id)
            .await?
            .ok_or(Error::NotFound("Theme not found"))
    }

    pub async fn in_use(&self, id: i64) -> Result<bool, Error> {
        Ok(themes::in_use(self.inventory.pool(), id).await?)
    }

    pub async fn stylesheet(&self, id: i64) -> Result<String, Error> {
        themes::stylesheet(self.inventory.pool(), id)
            .await?
            .ok_or(Error::NotFound("No published stylesheet"))
    }

    pub async fn asset(&self, id: i64, path: &str) -> Result<Asset, Error> {
        themes::asset(self.inventory.pool(), id, path)
            .await?
            .ok_or(Error::NotFound("No published asset"))
    }

    pub async fn preview(&self, id: i64) -> Result<Vec<vertex_theme::css::Part>, Error> {
        let css = themes::preview(self.inventory.pool(), id)
            .await?
            .ok_or(Error::NotFound("Theme not found"))?;
        vertex_theme::css::parse(&css)
            .map_err(|_| Error::Validation("Cannot preview the stored stylesheet"))
    }

    pub async fn preview_asset(&self, id: i64, path: &str) -> Result<Asset, Error> {
        themes::preview_asset(self.inventory.pool(), id, path)
            .await?
            .ok_or(Error::NotFound("Asset not found"))
    }

    pub async fn import(
        &self,
        user: &Principal,
        filename: &str,
        package: &[u8],
        theme: Theme,
    ) -> Result<String, Error> {
        let id = self.inventory.next_id()?;
        let (mut tx, actor) = self.inventory.begin(user, Permission::ThemesImport).await?;
        actor.require(Permission::ThemesView)?;
        actor.require(Permission::PanelConfigView)?;

        themes::insert(&mut tx, id, filename, package, &theme).await?;
        self.inventory.record(&mut tx, Change {
            actor_id: user.user_id,
            resource: "theme",
            resource_id: id,
            action: "theme.imported",
            details: json!({"name": theme.manifest.name, "version": theme.manifest.version}),
        }).await?;
        tx.commit().await?;
        Ok(id.to_string())
    }

    pub async fn replace(
        &self,
        user: &Principal,
        id: i64,
        expected: &str,
        filename: &str,
        package: &[u8],
        theme: &Theme,
    ) -> Result<(), Error> {
        let (mut tx, actor) = self.inventory.begin(user, Permission::ThemesUpdate).await?;
        actor.require(Permission::PanelConfigView)?;
        actor.require(Permission::ThemesView)?;
        actor.require(Permission::ThemesImport)?;
        actor.require(Permission::ThemesExport)?;

        if !themes::replace(&mut tx, id, expected, filename, package, theme).await? {
            return Err(Error::Conflict(
                "The theme changed or is in use. Reopen it or save a copy.",
            ));
        }
        self.inventory.record(&mut tx, Change {
            actor_id: user.user_id,
            resource: "theme",
            resource_id: id,
            action: "theme.replaced",
            details: json!({"previous_sha256": expected, "name": theme.manifest.name, "version": theme.manifest.version}),
        }).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete(&self, user: &Principal, id: i64) -> Result<(), Error> {
        let (mut tx, actor) = self.inventory.begin(user, Permission::ThemesDelete).await?;
        actor.require(Permission::ThemesView)?;
        actor.require(Permission::PanelConfigView)?;

        let name = themes::delete(&mut tx, id)
            .await?
            .ok_or(Error::NotFound("Theme not found"))?;
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: user.user_id,
                    resource: "theme",
                    resource_id: id,
                    action: "theme.deleted",
                    details: json!({"name":name}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

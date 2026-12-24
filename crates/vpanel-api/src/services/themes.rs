use super::{
    context::{AuditEvent, ServiceContext, ServiceError},
    sessions::Principal,
};
use crate::{
    db::{
        themes::{self, ThemeAsset, ThemeChoice, ThemeFile, ThemeSummary},
        users,
    },
    permissions::Permission,
};
use serde_json::json;
use vertex_theme::Theme;

pub struct ThemeService {
    context: ServiceContext,
}

impl ThemeService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list_themes(&self) -> Result<Vec<ThemeSummary>, ServiceError> {
        Ok(themes::list_themes(self.context.pool()).await?)
    }

    pub async fn list_selectable_themes(&self) -> Result<Vec<ThemeChoice>, ServiceError> {
        Ok(themes::list_selectable_themes(self.context.pool()).await?)
    }

    pub async fn get_selectable_thumbnail(&self, id: i64) -> Result<ThemeAsset, ServiceError> {
        themes::get_selectable_thumbnail(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("Theme thumbnail not found"))
    }

    pub async fn set_theme_availability(
        &self,
        user: &Principal,
        id: i64,
        revision: i32,
        user_selectable: bool,
    ) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ThemesApply)
            .await?;
        actor.require(Permission::PanelConfigView)?;
        actor.require(Permission::PanelConfigActivate)?;
        actor.require(Permission::ThemesView)?;

        if !themes::set_theme_availability(&mut tx, id, revision, user_selectable).await? {
            return Err(ServiceError::Conflict(
                "The theme changed. Refresh the theme library and try again.",
            ));
        }
        if !user_selectable {
            users::clear_theme_preferences(&mut tx, id).await?;
        }
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *user,
                    resource: "theme",
                    resource_id: id,
                    action: "theme.availability_updated",
                    details: json!({"user_selectable": user_selectable, "revision": revision}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn get_theme_file(&self, id: i64) -> Result<ThemeFile, ServiceError> {
        themes::get_theme_file(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("Theme not found"))
    }

    pub async fn theme_in_use(&self, id: i64) -> Result<bool, ServiceError> {
        Ok(themes::theme_in_use(self.context.pool(), id).await?)
    }

    pub async fn get_theme_stylesheet(&self, id: i64) -> Result<String, ServiceError> {
        themes::get_theme_stylesheet(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("No published stylesheet"))
    }

    pub async fn get_theme_asset(&self, id: i64, path: &str) -> Result<ThemeAsset, ServiceError> {
        themes::get_theme_asset(self.context.pool(), id, path)
            .await?
            .ok_or(ServiceError::NotFound("No published asset"))
    }

    pub async fn preview_theme(
        &self,
        id: i64,
    ) -> Result<Vec<vertex_theme::css::Part>, ServiceError> {
        let css = themes::preview_theme(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("Theme not found"))?;
        vertex_theme::css::parse(&css)
            .map_err(|_| ServiceError::Validation("Cannot preview the stored stylesheet"))
    }

    pub async fn get_theme_preview_asset(
        &self,
        id: i64,
        path: &str,
    ) -> Result<ThemeAsset, ServiceError> {
        themes::get_theme_preview_asset(self.context.pool(), id, path)
            .await?
            .ok_or(ServiceError::NotFound("Asset not found"))
    }

    pub async fn import_theme(
        &self,
        user: &Principal,
        filename: &str,
        package: &[u8],
        theme: Theme,
    ) -> Result<String, ServiceError> {
        let id = self.context.next_id()?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ThemesImport)
            .await?;
        actor.require(Permission::ThemesView)?;
        actor.require(Permission::PanelConfigView)?;

        themes::insert_theme(&mut tx, id, filename, package, &theme).await?;
        self.context.record_audit_event(&mut tx, AuditEvent {
            actor: *user,
            resource: "theme",
            resource_id: id,
            action: "theme.imported",
            details: json!({"name": theme.manifest.name, "version": theme.manifest.version}),
        }).await?;
        tx.commit().await?;
        Ok(id.to_string())
    }

    pub async fn replace_theme(
        &self,
        user: &Principal,
        id: i64,
        expected: &str,
        filename: &str,
        package: &[u8],
        theme: &Theme,
    ) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ThemesUpdate)
            .await?;
        actor.require(Permission::PanelConfigView)?;
        actor.require(Permission::ThemesView)?;
        actor.require(Permission::ThemesImport)?;
        actor.require(Permission::ThemesExport)?;

        if !themes::replace_theme(&mut tx, id, expected, filename, package, theme).await? {
            return Err(ServiceError::Conflict(
                "The theme changed or is in use. Reopen it or save a copy.",
            ));
        }
        self.context.record_audit_event(&mut tx, AuditEvent {
            actor: *user,
            resource: "theme",
            resource_id: id,
            action: "theme.replaced",
            details: json!({"previous_sha256": expected, "name": theme.manifest.name, "version": theme.manifest.version}),
        }).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_theme(&self, user: &Principal, id: i64) -> Result<(), ServiceError> {
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::ThemesDelete)
            .await?;
        actor.require(Permission::ThemesView)?;
        actor.require(Permission::PanelConfigView)?;

        let name = themes::delete_theme(&mut tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Theme not found"))?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *user,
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

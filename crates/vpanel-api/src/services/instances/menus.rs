//! Menu definitions live in vPanel. Keep vNode calls outside database transactions.

mod blueprint;
mod execution;
mod imports;
mod input;
mod items;
mod runner;
mod values;
mod worker;

use super::{InstanceScope, InstanceService, is_valid_remote_id};
use crate::{
    db::{
        Transaction,
        instances::{self, Instance, menus as db},
    },
    permissions::Permission::{self, *},
    services::{
        access::{AccessError::Forbidden, Actor},
        context::{AuditEvent, ServiceError},
    },
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;

pub(crate) use blueprint::DefaultMenus;
pub use execution::{ExecuteMenuItemInput, MenuApplication, MenuItemValue};
pub(crate) use imports::{MenuImport, MenuImportTargets, MenuReplacement};
pub use input::{MenuInput, MenuItemInput};
pub use items::MenuItemResponse;

#[derive(Serialize)]
pub struct Menu {
    id: String,
    instance_id: String,
    application_id: Option<String>,
    name: String,
    description: Option<String>,
    position: i32,
    created_by: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct MenuDetails {
    #[serde(flatten)]
    menu: Menu,
    items: Vec<MenuItemResponse>,
}

impl From<db::Menu> for Menu {
    fn from(row: db::Menu) -> Self {
        Self {
            id: row.id.to_string(),
            instance_id: row.instance_id.to_string(),
            application_id: row.application_id,
            name: row.name,
            description: row.description,
            position: row.position,
            created_by: row.created_by.map(|id| id.to_string()),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl InstanceService {
    pub async fn list_menus(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        application_id: Option<&str>,
    ) -> Result<Vec<Menu>, ServiceError> {
        let row = self.get_instance(actor, scope, instance_id).await?;
        require_view(actor, scope, &row, application_id.is_some())?;
        if application_id.is_some_and(|id| !is_valid_remote_id(id)) {
            return Err(ServiceError::Validation("Invalid application ID"));
        }

        let menus = db::list_menus(self.context.pool(), instance_id, application_id).await?;
        Ok(menus.into_iter().map(Menu::from).collect())
    }

    pub async fn get_menu(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        menu_id: i64,
    ) -> Result<MenuDetails, ServiceError> {
        let row = self.get_instance(actor, scope, instance_id).await?;
        let menu = db::get_menu(self.context.pool(), instance_id, menu_id)
            .await?
            .ok_or(ServiceError::NotFound("Menu not found"))?;
        require_view(actor, scope, &row, menu.application_id.is_some())?;

        let items = db::list_menu_items(self.context.pool(), instance_id, menu_id).await?;
        Ok(MenuDetails {
            menu: menu.into(),
            items: items.into_iter().map(MenuItemResponse::from).collect(),
        })
    }

    pub async fn create_menu(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        application_id: Option<&str>,
        input: MenuInput,
    ) -> Result<Menu, ServiceError> {
        let input = input.validate()?;
        let permission = manage_permission(application_id.is_some());
        let checked_instance = if let Some(app) = application_id {
            if !is_valid_remote_id(app) {
                return Err(ServiceError::Validation("Invalid application ID"));
            }

            let row = self.get_instance(actor, scope, instance_id).await?;
            scope.require_instance_permission(actor, &row, permission)?;
            let credentials = self.vnodes.credentials(row.vnode_id).await?;
            let node = self.vnodes.connect(&credentials).await?;
            execution::application_directory(&node, &row.remote_id, app).await?;
            Some((row.vnode_id, row.remote_id))
        } else {
            None
        };

        let (mut tx, current) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let row = instances::get_instance(&mut *tx, instance_id, scope.viewer(&current)?)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        scope.require_instance_permission(&current, &row, permission)?;
        if let Some((node, remote_id)) = checked_instance
            && (node != row.vnode_id || remote_id != row.remote_id)
        {
            return Err(ServiceError::Conflict(
                "Instance changed while checking the application",
            ));
        }

        let id = self.context.next_id()?;
        let new = db::NewMenu {
            id,
            instance_id,
            application_id,
            name: &input.name,
            description: input.description.as_deref(),
            created_by: current.principal.user_id(),
        };
        if !db::create_menu(&mut tx, new).await? {
            return Err(ServiceError::NotFound("Instance not found"));
        }

        let menu = db::get_menu(&mut *tx, instance_id, id)
            .await?
            .ok_or(ServiceError::NotFound("Menu not found"))?;
        self.record_menu_action(tx, &current, &menu, None, "instance.menu_created")
            .await?;
        Ok(menu.into())
    }

    pub async fn update_menu(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        menu_id: i64,
        input: MenuInput,
    ) -> Result<(), ServiceError> {
        let input = input.validate()?;
        let (mut tx, menu, _) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        if !db::update_menu(
            &mut tx,
            instance_id,
            menu_id,
            &input.name,
            input.description.as_deref(),
        )
        .await?
        {
            return Err(ServiceError::NotFound("Menu not found"));
        }
        self.record_menu_action(tx, actor, &menu, None, "instance.menu_updated")
            .await
    }

    pub async fn move_menu(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        menu_id: i64,
        position: i32,
    ) -> Result<(), ServiceError> {
        let (mut tx, menu, _) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        if !db::move_menu(&mut tx, instance_id, menu_id, position).await? {
            return Err(ServiceError::Validation("Invalid menu position"));
        }
        self.record_menu_action(tx, actor, &menu, None, "instance.menu_moved")
            .await
    }

    pub async fn delete_menu(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        menu_id: i64,
    ) -> Result<(), ServiceError> {
        let (mut tx, menu, can_exec) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        // Deleting a menu also removes every script attached to it.
        if !can_exec && db::menu_has_scripts(&mut tx, instance_id, menu_id, None).await? {
            return Err(Forbidden("Deleting a menu with scripts requires guest exec").into());
        }
        db::delete_menu(&mut tx, instance_id, menu_id)
            .await?
            .ok_or(ServiceError::NotFound("Menu not found"))?;
        self.record_menu_action(tx, actor, &menu, None, "instance.menu_deleted")
            .await
    }

    // Always derive the permission from the saved menu. A caller can't switch
    // levels by supplying an application ID with an edit.
    async fn begin_menu_edit(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        instance_id: i64,
        menu_id: i64,
    ) -> Result<(Transaction<'_>, db::Menu, bool), ServiceError> {
        let (mut tx, current) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let row = instances::get_instance(&mut *tx, instance_id, scope.viewer(&current)?)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        let menu = db::get_menu(&mut *tx, instance_id, menu_id)
            .await?
            .ok_or(ServiceError::NotFound("Menu not found"))?;

        scope.require_instance_permission(
            &current,
            &row,
            manage_permission(menu.application_id.is_some()),
        )?;
        let can_exec = scope
            .require_instance_permission(&current, &row, InstancesExec)
            .is_ok();
        Ok((tx, menu, can_exec))
    }

    async fn record_menu_action(
        &self,
        mut tx: Transaction<'_>,
        actor: &Actor,
        menu: &db::Menu,
        item_id: Option<i64>,
        action: &'static str,
    ) -> Result<(), ServiceError> {
        let change = AuditEvent {
            actor: actor.principal,
            resource: "instance",
            resource_id: menu.instance_id,
            action,
            details: json!({
                "menu_id": menu.id.to_string(),
                "application_id": menu.application_id,
                "item_id": item_id.map(|id| id.to_string()),
            }),
        };
        self.context.record_audit_event(&mut tx, change).await?;
        tx.commit().await?;
        Ok(())
    }
}

fn manage_permission(application: bool) -> Permission {
    if application {
        InstancesAppMenusManage
    } else {
        InstancesMenusManage
    }
}

fn use_permission(application: bool) -> Permission {
    if application {
        InstancesAppMenusUse
    } else {
        InstancesMenusUse
    }
}

// Managers can preview the layout without running its scripts.
fn require_view(
    actor: &Actor,
    scope: InstanceScope,
    row: &Instance,
    app: bool,
) -> Result<(), ServiceError> {
    match scope.require_instance_permission(actor, row, use_permission(app)) {
        Err(ServiceError::Access(Forbidden(_))) => {
            scope.require_instance_permission(actor, row, manage_permission(app))
        }
        result => result,
    }
}

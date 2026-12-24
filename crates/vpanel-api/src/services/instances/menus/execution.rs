use super::{
    Actor, Instance, InstanceScope, InstanceService, ServiceError, Transaction, db, instances,
    is_valid_remote_id, require_view, runner::Guest, use_permission, values,
};
use crate::{
    db::vnodes::credentials,
    services::vnodes::transport::{Connection, Failure},
};
use chrono::{DateTime, Utc};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Semaphore;

static MENU_REQUESTS: Semaphore = Semaphore::const_new(8);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecuteMenuItemInput {
    value: Option<Value>,
    #[serde(default)]
    confirmed: bool,
    updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct MenuItemValue {
    id: String,
    value: Option<Value>,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct MenuApplication {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct RemoteApplication {
    id: String,
    config: Config,
}

#[derive(Deserialize)]
struct Config {
    name: String,
    working_directory: String,
}

impl InstanceService {
    // App menu access doesn't grant access to the application's environment.
    pub async fn list_menu_applications(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
    ) -> Result<Vec<MenuApplication>, ServiceError> {
        let row = self.get_instance(actor, scope, id).await?;
        require_view(actor, scope, &row, true)?;
        let credentials = self.vnodes.credentials(row.vnode_id).await?;
        let node = self.vnodes.connect(&credentials).await?;
        Ok(applications(&node, &row.remote_id)
            .await?
            .into_iter()
            .map(|app| MenuApplication {
                id: app.id,
                name: app.config.name,
            })
            .collect())
    }

    pub async fn read_menu_values(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        menu_id: i64,
    ) -> Result<Vec<MenuItemValue>, ServiceError> {
        let _slot = MENU_REQUESTS
            .try_acquire()
            .map_err(|_| ServiceError::Busy)?;
        let (mut tx, row, menu) = self.begin_menu_use(actor, scope, id, menu_id).await?;
        let items = db::list_menu_getters(
            &mut tx,
            id,
            menu_id,
            vertex_blueprint::Limits::default().total_bytes,
        )
        .await?
        .ok_or(ServiceError::Validation(
            "Split the menu into smaller groups of scripts",
        ))?;
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let guest = self.menu_guest(tx, actor, row, menu, None).await?;
        let guest = &guest;
        Ok(stream::iter(items)
            .map(|item| async move { read(guest, &item).await })
            .buffered(4)
            .collect()
            .await)
    }

    pub async fn execute_menu_item(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        menu_id: i64,
        item_id: i64,
        input: ExecuteMenuItemInput,
    ) -> Result<MenuItemValue, ServiceError> {
        use db::MenuItemType::*;

        let _slot = MENU_REQUESTS
            .try_acquire()
            .map_err(|_| ServiceError::Busy)?;
        let (mut tx, row, menu) = self.begin_menu_use(actor, scope, id, menu_id).await?;
        let item = db::get_menu_item(&mut *tx, id, menu_id, item_id)
            .await?
            .ok_or(ServiceError::NotFound("Menu item not found"))?;
        if item.updated_at != input.updated_at {
            return Err(ServiceError::Conflict(
                "This control changed. Refresh the menu and review it again.",
            ));
        }
        if item.confirm && !input.confirmed {
            return Err(ServiceError::Validation("Confirm this action first"));
        }

        let value = match item.item_type {
            Button if input.value.is_none() => None,
            Button => return Err(ServiceError::Validation("Buttons do not accept a value")),
            InputInt | InputStr | Select | Bool | Slider => {
                let value = input
                    .value
                    .ok_or(ServiceError::Validation("Provide a value"))?;
                Some(values::argument(&item, &value)?)
            }
            _ => return Err(ServiceError::Validation("This item is read-only")),
        };
        let guest = self.menu_guest(tx, actor, row, menu, Some(item_id)).await?;
        if let Some(value) = value.as_deref() {
            guest.run(&item, "set", Some(value)).await?;
        } else {
            guest.run(&item, "run", None).await?;
        }
        self.webhooks.after_remote_change(self.context.pool(), crate::webhooks::events::Event::InstanceMenuActionExecuted,
            serde_json::json!({"instance_id": id.to_string(), "application_id": guest.application,
                "menu_id": menu_id.to_string(), "item_id": item_id.to_string()})).await;
        if value.is_some() {
            // The getter reports the persisted value, even when the app normalizes it.
            let mut result = read(&guest, &item).await;
            if result.error.is_some() {
                result.error = Some(
                    "The script finished but its new value could not be read. Refresh to check it."
                        .into(),
                );
            }
            return Ok(result);
        }

        Ok(MenuItemValue {
            id: item_id.to_string(),
            value: None,
            error: None,
        })
    }

    async fn begin_menu_use(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        menu_id: i64,
    ) -> Result<(Transaction<'_>, Instance, db::Menu), ServiceError> {
        let (mut tx, current) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let row = instances::get_instance(&mut *tx, id, scope.viewer(&current)?)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        let menu = db::get_menu(&mut *tx, id, menu_id)
            .await?
            .ok_or(ServiceError::NotFound("Menu not found"))?;
        scope.require_instance_permission(
            &current,
            &row,
            use_permission(menu.application_id.is_some()),
        )?;
        Ok((tx, row, menu))
    }

    async fn menu_guest(
        &self,
        mut tx: Transaction<'_>,
        actor: &Actor,
        row: Instance,
        menu: db::Menu,
        item: Option<i64>,
    ) -> Result<Guest, ServiceError> {
        let credentials = credentials::lock_vnode_credentials(&mut tx, row.vnode_id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))?;
        let action = if item.is_some() {
            "instance.menu_action_requested"
        } else {
            "instance.menu_read_requested"
        };
        self.record_menu_action(tx, actor, &menu, item, action)
            .await?;

        let node = self.vnodes.connect(&credentials).await?;
        let directory = match &menu.application_id {
            Some(app) => application_directory(&node, &row.remote_id, app).await?,
            None => "/".to_owned(),
        };
        Ok(Guest {
            node,
            remote: row.remote_id,
            directory,
            application: menu.application_id,
        })
    }
}

pub(super) async fn application_ids(
    node: &Connection,
    remote: &str,
) -> Result<Vec<String>, ServiceError> {
    let mut ids = Vec::new();
    for app in applications(node, remote).await? {
        check_directory(&app.config.working_directory)?;
        ids.push(app.id);
    }
    Ok(ids)
}

pub(super) async fn application_directory(
    node: &Connection,
    remote: &str,
    id: &str,
) -> Result<String, ServiceError> {
    let app = applications(node, remote)
        .await?
        .into_iter()
        .find(|app| app.id == id)
        .ok_or(ServiceError::NotFound(
            "Application not found on this instance",
        ))?;
    check_directory(&app.config.working_directory)?;
    Ok(app.config.working_directory)
}

fn check_directory(directory: &str) -> Result<(), ServiceError> {
    if !directory.starts_with('/') || directory.contains('\0') {
        return Err(Failure::InvalidResponse.into());
    }
    Ok(())
}

async fn applications(
    node: &Connection,
    remote: &str,
) -> Result<Vec<RemoteApplication>, ServiceError> {
    let apps: Vec<RemoteApplication> = node
        .network_read(&format!("/instances/{remote}/applications"))
        .await?;
    if apps.iter().any(|app| !is_valid_remote_id(&app.id)) {
        return Err(Failure::InvalidResponse.into());
    }
    Ok(apps)
}

async fn read(guest: &Guest, item: &db::MenuItem) -> MenuItemValue {
    let result = guest
        .run(item, "get", None)
        .await
        .and_then(|stdout| values::reading(item, &stdout));
    let (value, error) = match result {
        Ok(value) => (Some(value), None),
        Err(error) => (None, Some(error.to_string())),
    };
    MenuItemValue {
        id: item.id.to_string(),
        value,
        error,
    }
}

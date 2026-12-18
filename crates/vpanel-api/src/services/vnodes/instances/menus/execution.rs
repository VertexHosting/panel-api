use super::{
    Actor, Error, Instance, Scope, Transaction, VNodeService, authorize, db, instances,
    require_view, runner::Guest, use_permission, valid_id, values,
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
pub struct Execute {
    value: Option<Value>,
    #[serde(default)]
    confirmed: bool,
    updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct Reading {
    id: String,
    value: Option<Value>,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct Application {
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

async fn applications(node: &Connection, remote: &str) -> Result<Vec<RemoteApplication>, Error> {
    let apps: Vec<RemoteApplication> = node
        .network_read(&format!("/instances/{remote}/applications"))
        .await?;
    if apps.iter().any(|app| !valid_id(&app.id)) {
        return Err(Failure::InvalidResponse.into());
    }
    Ok(apps)
}

pub(super) async fn application_directory(
    node: &Connection,
    remote: &str,
    id: &str,
) -> Result<String, Error> {
    let app = applications(node, remote)
        .await?
        .into_iter()
        .find(|app| app.id == id)
        .ok_or(Error::NotFound("Application not found on this instance"))?;
    let directory = app.config.working_directory;
    if !directory.starts_with('/') || directory.contains('\0') {
        return Err(Failure::InvalidResponse.into());
    }
    Ok(directory)
}

async fn read(guest: &Guest, item: &db::MenuItem) -> Reading {
    let result = guest
        .run(item, "get", None)
        .await
        .and_then(|stdout| values::reading(item, &stdout));
    let (value, error) = match result {
        Ok(value) => (Some(value), None),
        Err(error) => (None, Some(error.to_string())),
    };
    Reading {
        id: item.id.to_string(),
        value,
        error,
    }
}

impl VNodeService {
    // App menu access doesn't grant access to the application's environment.
    pub async fn menu_applications(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
    ) -> Result<Vec<Application>, Error> {
        let row = self.instance(actor, scope, id).await?;
        require_view(actor, scope, &row, true)?;
        let credentials = self.credentials(row.vnode_id).await?;
        let node = self.connect(&credentials).await?;
        Ok(applications(&node, &row.remote_id)
            .await?
            .into_iter()
            .map(|app| Application {
                id: app.id,
                name: app.config.name,
            })
            .collect())
    }

    async fn begin_menu_use(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        menu_id: i64,
    ) -> Result<(Transaction<'_>, Instance, db::Menu), Error> {
        let (mut tx, current) = self.context.authorized(&actor.principal).await?;
        let row = instances::get(&mut *tx, id, scope.viewer(&current)?)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;
        let menu = db::get(&mut *tx, id, menu_id)
            .await?
            .ok_or(Error::NotFound("Menu not found"))?;
        authorize(
            &current,
            scope,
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
    ) -> Result<Guest, Error> {
        let credentials = credentials::lock(&mut tx, row.vnode_id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;
        let action = if item.is_some() {
            "instance.menu_action_requested"
        } else {
            "instance.menu_read_requested"
        };
        self.record_menu_action(tx, actor, &menu, item, action)
            .await?;

        let node = self.connect(&credentials).await?;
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

    pub async fn menu_values(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        menu_id: i64,
    ) -> Result<Vec<Reading>, Error> {
        let _slot = MENU_REQUESTS.try_acquire().map_err(|_| Error::Busy)?;
        let (mut tx, row, menu) = self.begin_menu_use(actor, scope, id, menu_id).await?;
        let items = db::getters(
            &mut tx,
            id,
            menu_id,
            vertex_blueprint::Limits::default().total_bytes,
        )
        .await?
        .ok_or(Error::Validation(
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
        scope: Scope,
        id: i64,
        menu_id: i64,
        item_id: i64,
        input: Execute,
    ) -> Result<Reading, Error> {
        use db::MenuItemType::*;

        let _slot = MENU_REQUESTS.try_acquire().map_err(|_| Error::Busy)?;
        let (mut tx, row, menu) = self.begin_menu_use(actor, scope, id, menu_id).await?;
        let item = db::get_item(&mut *tx, id, menu_id, item_id)
            .await?
            .ok_or(Error::NotFound("Menu item not found"))?;
        if item.updated_at != input.updated_at {
            return Err(Error::Conflict(
                "This control changed. Refresh the menu and review it again.",
            ));
        }
        if item.confirm && !input.confirmed {
            return Err(Error::Validation("Confirm this action first"));
        }

        let value = match item.item_type {
            Button if input.value.is_none() => None,
            Button => return Err(Error::Validation("Buttons do not accept a value")),
            InputInt | InputStr | Select | Bool | Slider => {
                let value = input.value.ok_or(Error::Validation("Provide a value"))?;
                Some(values::argument(&item, &value)?)
            }
            _ => return Err(Error::Validation("This item is read-only")),
        };
        let guest = self.menu_guest(tx, actor, row, menu, Some(item_id)).await?;
        if let Some(value) = value {
            guest.run(&item, "set", Some(&value)).await?;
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

        guest.run(&item, "run", None).await?;
        Ok(Reading {
            id: item_id.to_string(),
            value: None,
            error: None,
        })
    }
}

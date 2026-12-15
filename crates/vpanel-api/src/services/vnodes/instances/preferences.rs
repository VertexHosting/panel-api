use super::{Scope, VNodeService, authorize, valid_id};
use crate::{
    db::instances::{self, preferences},
    permissions::Permission,
    services::{
        access::Actor,
        inventory::{Change, Error},
        vnodes::{networking::GuestNetwork, transport::Failure},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Primary {
    application_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    name: String,
    display_name: String,
}

pub enum Preference {
    Application(Primary),
    Allocation(Rename),
}

impl Preference {
    fn authorize(
        &self,
        actor: &Actor,
        scope: Scope,
        row: &instances::Instance,
    ) -> Result<(), Error> {
        match self {
            Self::Application(_) => {
                authorize(actor, scope, row, Permission::InstancesAppsView)?;
                authorize(actor, scope, row, Permission::InstancesAppsManage)
            }
            Self::Allocation(_) => {
                if scope != Scope::Admin {
                    return Err(Error::NotFound("Instance not found"));
                }
                authorize(actor, scope, row, Permission::InstancesPorts)
            }
        }
    }
}

#[derive(Deserialize)]
struct App {
    id: String,
}

impl VNodeService {
    pub async fn mark_primary(&self, id: i64, data: &mut Value) -> Result<(), Error> {
        let apps = data.as_array_mut().ok_or(Failure::InvalidResponse)?;
        if apps.is_empty() {
            return Ok(());
        }
        let saved = preferences::primary(self.inventory.pool(), id).await?;
        // A deletion or reinstall must never silently select an unrelated app by ID order.
        for app in apps {
            let app_id = app["id"].as_str().ok_or(Failure::InvalidResponse)?;
            let primary = saved.as_deref() == Some(app_id);
            app.as_object_mut()
                .ok_or(Failure::InvalidResponse)?
                .insert("primary".into(), json!(primary));
        }
        Ok(())
    }

    pub async fn set_preference(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        setting: Preference,
    ) -> Result<(), Error> {
        let row = self.instance(actor, scope, id).await?;
        setting.authorize(actor, scope, &row)?;
        let node = self.connect(&self.credentials(row.vnode_id).await?).await?;
        let base = format!("/instances/{}", row.remote_id);

        // Resolve the live resource before taking the shared access lock.
        let device = match &setting {
            Preference::Application(input) => {
                if !valid_id(&input.application_id) {
                    return Err(Error::Validation("Invalid application ID"));
                }
                let apps: Vec<App> = node.network_read(&format!("{base}/applications")).await?;
                if !apps.iter().any(|app| app.id == input.application_id) {
                    return Err(Error::NotFound("Application not found on this instance"));
                }
                None
            }
            Preference::Allocation(input) => {
                if input.display_name.trim().chars().count() > 64
                    || input.display_name.chars().any(char::is_control)
                {
                    return Err(Error::Validation("Use up to 64 characters on one line"));
                }
                let network: GuestNetwork =
                    node.network_read(&format!("{base}/networking")).await?;
                Some(
                    network
                        .port_device(&input.name)
                        .ok_or(Error::NotFound("Allocation not found on this instance"))?
                        .to_owned(),
                )
            }
        };

        let (mut tx, current) = self.inventory.authorized(&actor.principal).await?;
        let viewer = scope.viewer(&current)?;
        let row = instances::get(&mut *tx, id, viewer)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;
        setting.authorize(&current, scope, &row)?;

        let (action, details) = match setting {
            Preference::Application(input) => {
                preferences::set_primary(&mut tx, id, &input.application_id).await?;
                (
                    "instance.primary_application_changed",
                    json!({"application_id":input.application_id}),
                )
            }
            Preference::Allocation(input) => {
                let key = device.ok_or(Failure::InvalidResponse)?;
                preferences::rename(&mut tx, id, &input.name, &key, input.display_name.trim())
                    .await?;
                (
                    "instance.allocation_renamed",
                    json!({"name":input.name,"display_name":input.display_name.trim()}),
                )
            }
        };
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: current.principal.user_id,
                    resource: "instance",
                    resource_id: id,
                    action,
                    details,
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

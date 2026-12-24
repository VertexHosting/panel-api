use super::{InstanceScope, InstanceService, is_valid_remote_id};
use crate::{
    db::instances::{self, preferences},
    permissions::Permission,
    services::{
        access::Actor,
        context::{AuditEvent, ServiceError},
        vnodes::{networking::GuestNetwork, transport::Failure},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryApplicationInput {
    application_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenameAllocationInput {
    name: String,
    display_name: String,
}

pub enum InstancePreference {
    SetApplication(PrimaryApplicationInput),
    RemoveApplication(PrimaryApplicationInput),
    Allocation(RenameAllocationInput),
}

#[derive(Deserialize)]
struct App {
    id: String,
}

impl InstancePreference {
    fn authorize(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        row: &instances::Instance,
    ) -> Result<(), ServiceError> {
        match self {
            Self::SetApplication(_) | Self::RemoveApplication(_) => {
                scope.require_instance_permission(actor, row, Permission::InstancesAppsView)?;
                scope.require_instance_permission(actor, row, Permission::InstancesAppsManage)
            }
            Self::Allocation(_) => {
                if scope != InstanceScope::Admin {
                    return Err(ServiceError::NotFound("Instance not found"));
                }
                scope.require_instance_permission(actor, row, Permission::InstancesPorts)
            }
        }
    }
}

impl InstanceService {
    pub async fn mark_primary_application_in_response(
        &self,
        id: i64,
        data: &mut Value,
    ) -> Result<(), ServiceError> {
        let apps = data.as_array_mut().ok_or(Failure::InvalidResponse)?;
        if apps.is_empty() {
            return Ok(());
        }
        let saved = preferences::get_primary_application(self.context.pool(), id).await?;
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

    pub async fn set_instance_preference(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        setting: InstancePreference,
    ) -> Result<(), ServiceError> {
        let row = self.get_instance(actor, scope, id).await?;
        setting.authorize(actor, scope, &row)?;
        let node = self
            .vnodes
            .connect(&self.vnodes.credentials(row.vnode_id).await?)
            .await?;
        let base = format!("/instances/{}", row.remote_id);

        // Resolve the live resource before taking the shared access lock.
        let device = match &setting {
            InstancePreference::SetApplication(input) => {
                if !is_valid_remote_id(&input.application_id) {
                    return Err(ServiceError::Validation("Invalid application ID"));
                }
                let apps: Vec<App> = node.network_read(&format!("{base}/applications")).await?;
                if !apps.iter().any(|app| app.id == input.application_id) {
                    return Err(ServiceError::NotFound(
                        "Application not found on this instance",
                    ));
                }
                None
            }
            InstancePreference::RemoveApplication(input) => {
                if !is_valid_remote_id(&input.application_id) {
                    return Err(ServiceError::Validation("Invalid application ID"));
                }
                None
            }
            InstancePreference::Allocation(input) => {
                if input.display_name.trim().chars().count() > 64
                    || input.display_name.chars().any(char::is_control)
                {
                    return Err(ServiceError::Validation(
                        "Use up to 64 characters on one line",
                    ));
                }
                let network: GuestNetwork =
                    node.network_read(&format!("{base}/networking")).await?;
                Some(
                    network
                        .port_device(&input.name)
                        .ok_or(ServiceError::NotFound(
                            "Allocation not found on this instance",
                        ))?
                        .to_owned(),
                )
            }
        };

        let (mut tx, current) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        let viewer = scope.viewer(&current)?;
        let row = instances::get_instance(&mut *tx, id, viewer)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        setting.authorize(&current, scope, &row)?;

        let (action, mut details) = match setting {
            InstancePreference::SetApplication(input) => {
                preferences::set_primary_application(&mut tx, id, &input.application_id).await?;
                (
                    "instance.primary_application_changed",
                    json!({"application_id":input.application_id}),
                )
            }
            InstancePreference::RemoveApplication(input) => {
                preferences::remove_primary_application(&mut tx, id, &input.application_id).await?;
                (
                    "instance.primary_application_changed",
                    json!({"application_id":input.application_id}),
                )
            }
            InstancePreference::Allocation(input) => {
                let key = device.ok_or(Failure::InvalidResponse)?;
                preferences::set_allocation_display_name(
                    &mut tx,
                    id,
                    &input.name,
                    &key,
                    input.display_name.trim(),
                )
                .await?;
                (
                    "instance.allocation_renamed",
                    json!({"name":input.name,"display_name":input.display_name.trim()}),
                )
            }
        };
        details["vnode_id"] = json!(row.vnode_id.to_string());
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: current.principal,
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

    pub async fn set_instance_favorite(
        &self,
        actor: &Actor,
        instance_id: i64,
        favorite: bool,
    ) -> Result<(), ServiceError> {
        let row = self
            .get_instance(actor, InstanceScope::Workspace, instance_id)
            .await?;
        let user_id = actor.principal.session()?.user_id;
        let mut tx = self.context.pool().begin().await?;
        if instances::set_instance_favorite(&mut tx, favorite, user_id, instance_id).await? {
            use crate::webhooks::events::Event;
            let event = if favorite {
                Event::InstanceFavorited
            } else {
                Event::InstanceUnfavorited
            };
            self.webhooks.publish(&mut tx, event, json!({
                "user_id": user_id.to_string(), "instance_id": instance_id.to_string(), "vnode_id": row.vnode_id.to_string(),
            })).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

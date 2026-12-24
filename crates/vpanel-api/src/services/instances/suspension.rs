use super::{InstanceService, gateway};
use crate::{
    db::{instances, vnodes::credentials},
    permissions::Permission,
    services::{
        access::Actor,
        context::{AuditEvent, ServiceError},
        vnodes::transport::Failure,
    },
};
use reqwest::{Method, StatusCode};
use serde_json::json;
use std::time::Duration;

impl InstanceService {
    pub async fn set_instance_suspension(
        &self,
        actor: &Actor,
        instance_id: i64,
        suspend: bool,
    ) -> Result<(), ServiceError> {
        let permission = if suspend {
            Permission::InstancesSuspend
        } else {
            Permission::InstancesUnsuspend
        };

        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(&actor.principal, permission)
            .await?;
        actor.require(Permission::InstancesView)?;

        let (vnode_id, remote_id, was_suspended) =
            instances::set_instance_suspension(&mut tx, instance_id, suspend)
                .await?
                .ok_or(ServiceError::NotFound("Instance not found"))?;

        let event = AuditEvent {
            actor: actor.principal,
            resource: "instance",
            resource_id: instance_id,
            action: if suspend {
                "instances.suspended"
            } else {
                "instances.unsuspended"
            },
            details: json!({"suspended": suspend}),
        };
        self.context.record_audit_event(&mut tx, event).await?;

        // A retry after a shutdown failure must not announce the same change twice.
        if suspend != was_suspended {
            use crate::webhooks::events::Event;
            let event = if suspend {
                Event::InstanceSuspended
            } else {
                Event::InstanceUnsuspended
            };
            self.webhooks
                .instance_event(&mut tx, event, instance_id, vnode_id)
                .await?;
        }
        if !suspend {
            tx.commit().await?;
            return Ok(());
        }

        let target = credentials::lock_vnode_credentials(&mut tx, vnode_id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))?;
        // Commit the access restriction before waiting on a potentially offline node.
        tx.commit().await?;

        if let Err(error) = self
            .stop_suspended_instance(instance_id, &target, &remote_id)
            .await
        {
            tracing::warn!(instance_id, %error, "Suspension shutdown was not confirmed");
            if matches!(error, ServiceError::Conflict(_)) {
                return Err(error);
            }
            return Err(ServiceError::Conflict(
                "Access is suspended, but vNode did not confirm shutdown. Check the power state and retry the stop.",
            ));
        }
        Ok(())
    }

    async fn stop_suspended_instance(
        &self,
        id: i64,
        target: &credentials::Credentials,
        remote_id: &str,
    ) -> Result<(), ServiceError> {
        let node = self.vnodes.connect(target).await?;
        let path = format!("/instances/{remote_id}");
        let response = node
            .request(Method::GET, &format!("{path}/details"))?
            .send()
            .await
            .map_err(|_| Failure::Connection)?;
        if response.status() != StatusCode::OK {
            return Err(Failure::Unavailable.into());
        }
        let details = gateway::decode(response, true).await?;
        let guest = &details["instance"];
        if guest["status"] == "Stopped" {
            return Ok(());
        }
        // Incus deletes ephemeral guests when they stop.
        if guest["ephemeral"]
            .as_bool()
            .ok_or(Failure::InvalidResponse)?
        {
            return Err(ServiceError::Conflict(
                "Access is suspended. This instance is ephemeral, so stopping it would delete it. It was left running.",
            ));
        }

        if instances::is_instance_suspended(self.context.pool(), id).await? != Some(true) {
            return Err(ServiceError::Conflict(
                "Suspension was lifted before shutdown",
            ));
        }

        let response = node
            .request(Method::POST, &format!("{path}/stop"))?
            .timeout(Duration::from_secs(300))
            .send()
            .await
            .map_err(|_| Failure::Unconfirmed)?;
        if response.status() != StatusCode::NO_CONTENT {
            return Err(Failure::Unconfirmed.into());
        }
        Ok(())
    }
}

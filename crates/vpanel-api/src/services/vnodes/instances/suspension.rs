use super::{VNodeService, gateway};
use crate::{
    db::{instances, vnodes::credentials},
    permissions::Permission,
    services::{
        access::Actor,
        context::{Change, Error},
        vnodes::transport::Failure,
    },
};
use reqwest::{Method, StatusCode};
use serde_json::json;
use std::time::Duration;

pub struct Input {
    pub suspend: bool,
    pub instance_id: i64,
}

impl VNodeService {
    pub async fn suspension(&self, actor: Actor, input: Input) -> Result<(), Error> {
        let permission = if input.suspend {
            Permission::InstancesSuspend
        } else {
            Permission::InstancesUnsuspend
        };

        let (mut tx, actor) = self.context.begin(&actor.principal, permission).await?;
        actor.require(Permission::InstancesView)?;

        let (vnode_id, remote_id) =
            instances::manage_suspension(&mut tx, input.instance_id, input.suspend)
                .await?
                .ok_or(Error::NotFound("Instance not found"))?;

        let event = Change {
            actor: actor.principal,
            resource: "instance",
            resource_id: input.instance_id,
            action: if input.suspend {
                "instances.suspended"
            } else {
                "instances.unsuspended"
            },
            details: json!({"suspended": input.suspend}),
        };
        self.context.record(&mut tx, event).await?;

        if !input.suspend {
            tx.commit().await?;
            return Ok(());
        }

        let target = credentials::lock(&mut tx, vnode_id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;
        // Commit the access restriction before waiting on a potentially offline node.
        tx.commit().await?;

        self.stop_suspended(input.instance_id, &target, &remote_id)
            .await
            .map_err(|error| {
                tracing::warn!(instance_id = input.instance_id, %error, "Suspension shutdown was not confirmed");
                match error {
                    Error::Conflict(_) => error,
                    _ => Error::Conflict(
                        "Access is suspended, but vNode did not confirm shutdown. Check the power state and retry the stop.",
                    ),
                }
            })
    }

    async fn stop_suspended(
        &self,
        id: i64,
        target: &credentials::Credentials,
        remote_id: &str,
    ) -> Result<(), Error> {
        let node = self.connect(target).await?;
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
            return Err(Error::Conflict(
                "Access is suspended. This instance is ephemeral, so stopping it would delete it. It was left running.",
            ));
        }

        if instances::suspended(self.context.pool(), id).await? != Some(true) {
            return Err(Error::Conflict("Suspension was lifted before shutdown"));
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

use super::{VNode, VNodeService, require_location, token_context};
use crate::{
    db::vnodes::mutations,
    permissions::Permission,
    security::secret::SecretString,
    services::{
        context::{Change, Error, validation},
        sessions::Principal,
    },
    types::patch::Patch,
};
use serde_json::json;

pub struct Input {
    pub location_id: Option<i64>,
    pub label: Option<String>,
    pub load_offset: Option<i16>,
    pub accepts_deployments: Option<bool>,
    pub description: Patch<String>,
}

impl VNodeService {
    pub async fn update(
        &self,
        principal: &Principal,
        id: i64,
        input: Input,
    ) -> Result<VNode, Error> {
        if input.location_id.is_none()
            && input.label.is_none()
            && input.load_offset.is_none()
            && input.accepts_deployments.is_none()
            && !input.description.changed()
        {
            return Err(Error::Validation(
                "Provide at least one vNode metadata field to update",
            ));
        }

        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::VNodesUpdate)
            .await?;
        let current = self.node_in(&mut transaction, id).await?;

        let location_id = input.location_id.unwrap_or(current.location_id);
        let load_offset = input.load_offset.unwrap_or(current.load_offset);
        super::validate_load_offset(load_offset)?;
        require_location(&mut transaction, location_id).await?;

        let label = input
            .label
            .as_deref()
            .map(validation::label)
            .transpose()?
            .unwrap_or(current.label);
        let description = validation::description(input.description.resolve(current.description))?;

        let node = mutations::update(
            &mut transaction,
            id,
            mutations::Input {
                location_id,
                label: &label,
                description: description.as_deref(),
                load_offset,
                accepts_deployments: input
                    .accepts_deployments
                    .unwrap_or(current.accepts_deployments),
            },
        )
        .await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.updated",
                    details: json!({"location_id": location_id.to_string(), "label": label, "load_offset": load_offset, "accepts_deployments":node.accepts_deployments}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(node)
    }

    pub async fn change_endpoint(
        &self,
        principal: &Principal,
        id: i64,
        endpoint: String,
        api_token: SecretString,
    ) -> Result<VNode, Error> {
        let endpoint = validation::endpoint(&endpoint).await?;
        validation::token(&api_token)?;

        let (mut transaction, actor) = self
            .context
            .begin(principal, Permission::VNodesUpdateEndpoint)
            .await?;
        // Endpoint permission alone must not redirect an existing secret to a new host.
        actor.require(Permission::VNodesRotateCredentials)?;
        let current = self.node_in(&mut transaction, id).await?;

        let encrypted = self
            .encryption
            .encrypt(&token_context(id, &endpoint), api_token.expose().as_bytes())?;
        let node = mutations::endpoint(&mut transaction, id, &endpoint, &encrypted).await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.endpoint_changed",
                    details: json!({"before": current.endpoint, "after": endpoint}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(node)
    }

    pub async fn set_maintenance(
        &self,
        principal: &Principal,
        id: i64,
        enabled: bool,
    ) -> Result<VNode, Error> {
        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::VNodesSetMaintenance)
            .await?;
        let current = self.node_in(&mut transaction, id).await?;
        let node = mutations::maintenance(&mut transaction, id, enabled).await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.maintenance_changed",
                    details: json!({"before": current.maintenance_mode, "after": enabled}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(node)
    }

    pub async fn delete(&self, principal: &Principal, id: i64) -> Result<(), Error> {
        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::VNodesDelete)
            .await?;
        let current = self.node_in(&mut transaction, id).await?;

        if crate::db::instances::registered(&mut transaction, id).await? {
            return Err(Error::Conflict(
                "Remove the instances registered on this vNode first",
            ));
        }
        mutations::delete(&mut transaction, id).await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.deleted",
                    details: json!({"endpoint": current.endpoint, "label": current.label}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(())
    }
}

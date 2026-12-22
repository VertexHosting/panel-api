mod credentials;
pub mod metrics;
pub mod monitoring;
pub mod networking;
pub(crate) mod transport;

use crate::{
    db::{Transaction, vnode_locations, vnodes},
    permissions::Permission,
    security::secret::SecretString,
    services::{
        context::{AuditEvent, ServiceContext, ServiceError, validation},
        encryption::{Context, EncryptionService},
        sessions::Principal,
    },
    types::patch::Patch,
};
use serde_json::json;

pub use vnodes::VNode;

// This identifier is authenticated with persisted ciphertext; never rename it.
// damn there go my plans for today
const TOKEN_PURPOSE: &str = "vnodes.api_token";

pub struct CreateVNodeInput {
    pub location_id: i64,
    pub label: String,
    pub description: Option<String>,
    pub endpoint: String,
    pub api_token: SecretString,
    pub maintenance_mode: bool,
    pub load_offset: i16,
    pub accepts_deployments: bool,
}

pub struct UpdateVNodeInput {
    pub location_id: Option<i64>,
    pub label: Option<String>,
    pub load_offset: Option<i16>,
    pub accepts_deployments: Option<bool>,
    pub description: Patch<String>,
}

#[derive(Clone)]
pub struct VNodeService {
    context: ServiceContext,
    encryption: EncryptionService,
    monitor: monitoring::Monitor,
}

impl VNodeService {
    pub fn new(context: ServiceContext, encryption: EncryptionService) -> Self {
        Self {
            context,
            encryption,
            monitor: monitoring::Monitor::new(),
        }
    }

    pub async fn list_vnodes(
        &self,
        before: Option<i64>,
        limit: i64,
        location_id: Option<i64>,
        maintenance_mode: Option<bool>,
    ) -> Result<Vec<VNode>, ServiceError> {
        Ok(vnodes::list_vnodes(
            self.context.pool(),
            before,
            limit,
            location_id,
            maintenance_mode,
        )
        .await?)
    }

    pub async fn get_vnode(&self, id: i64) -> Result<VNode, ServiceError> {
        vnodes::get_vnode(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))
    }

    pub(super) async fn lock_vnode(
        &self,
        transaction: &mut Transaction<'_>,
        id: i64,
    ) -> Result<VNode, ServiceError> {
        vnodes::lock_vnode(transaction, id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))
    }

    pub async fn create_vnode(
        &self,
        principal: &Principal,
        input: CreateVNodeInput,
    ) -> Result<VNode, ServiceError> {
        // 1. Validate input, including private-network checks before opening the transaction.
        let label = validation::label(&input.label)?;
        let description = validation::description(input.description)?;
        Self::validate_load_offset(input.load_offset)?;
        let endpoint = validation::endpoint(&input.endpoint).await?;
        validation::token(&input.api_token)?;

        // 2. Re-authorize and encrypt for this exact record and endpoint.
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesCreate)
            .await?;
        Self::require_location(&mut transaction, input.location_id).await?;

        let id = self.context.next_id()?;
        let encrypted = self.encryption.encrypt(
            &token_context(id, &endpoint),
            input.api_token.expose().as_bytes(),
        )?;

        let node = vnodes::create_vnode(
            &mut transaction,
            vnodes::NewVNode {
                id,
                actor_id: principal.user_id(),
                metadata: vnodes::VNodeMetadata {
                    location_id: input.location_id,
                    label: &label,
                    description: description.as_deref(),
                    load_offset: input.load_offset,
                    accepts_deployments: input.accepts_deployments,
                },
                endpoint: &endpoint,
                encrypted_token: &encrypted,
                maintenance_mode: input.maintenance_mode,
            },
        )
        .await?;

        // 3. Whitelist audit metadata; credentials and ciphertext never enter the event.
        self.context.record_audit_event(&mut transaction, AuditEvent {
            actor: *principal, resource: "vnode", resource_id: id,
            action: "vnode.created", details: json!({"location_id": input.location_id.to_string(), "endpoint": endpoint, "label": label, "load_offset": input.load_offset, "accepts_deployments": input.accepts_deployments}),
        }).await?;

        transaction.commit().await?;

        Ok(node)
    }

    pub async fn update_vnode(
        &self,
        principal: &Principal,
        id: i64,
        input: UpdateVNodeInput,
    ) -> Result<VNode, ServiceError> {
        if input.location_id.is_none()
            && input.label.is_none()
            && input.load_offset.is_none()
            && input.accepts_deployments.is_none()
            && !input.description.changed()
        {
            return Err(ServiceError::Validation(
                "Provide at least one vNode metadata field to update",
            ));
        }

        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesUpdate)
            .await?;
        let current = self.lock_vnode(&mut transaction, id).await?;

        let location_id = input.location_id.unwrap_or(current.location_id);
        let load_offset = input.load_offset.unwrap_or(current.load_offset);
        Self::validate_load_offset(load_offset)?;
        Self::require_location(&mut transaction, location_id).await?;

        let label = input
            .label
            .as_deref()
            .map(validation::label)
            .transpose()?
            .unwrap_or(current.label);
        let description = validation::description(input.description.resolve(current.description))?;

        let node = vnodes::update_vnode(
            &mut transaction,
            id,
            vnodes::VNodeMetadata {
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
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    pub async fn change_vnode_endpoint(
        &self,
        principal: &Principal,
        id: i64,
        endpoint: String,
        api_token: SecretString,
    ) -> Result<VNode, ServiceError> {
        let endpoint = validation::endpoint(&endpoint).await?;
        validation::token(&api_token)?;

        let (mut transaction, actor) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesUpdateEndpoint)
            .await?;
        // Endpoint permission alone must not redirect an existing secret to a new host.
        actor.require(Permission::VNodesRotateCredentials)?;
        let current = self.lock_vnode(&mut transaction, id).await?;

        let encrypted = self
            .encryption
            .encrypt(&token_context(id, &endpoint), api_token.expose().as_bytes())?;
        let node =
            vnodes::change_vnode_endpoint(&mut transaction, id, &endpoint, &encrypted).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    pub async fn set_vnode_maintenance(
        &self,
        principal: &Principal,
        id: i64,
        enabled: bool,
    ) -> Result<VNode, ServiceError> {
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesSetMaintenance)
            .await?;
        let current = self.lock_vnode(&mut transaction, id).await?;
        let node = vnodes::set_vnode_maintenance(&mut transaction, id, enabled).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    pub async fn delete_vnode(&self, principal: &Principal, id: i64) -> Result<(), ServiceError> {
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesDelete)
            .await?;
        let current = self.lock_vnode(&mut transaction, id).await?;

        if crate::db::instances::vnode_has_instances(&mut transaction, id).await? {
            return Err(ServiceError::Conflict(
                "Remove the instances registered on this vNode first",
            ));
        }
        vnodes::delete_vnode(&mut transaction, id).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    fn validate_load_offset(offset: i16) -> Result<(), ServiceError> {
        if !(-100..=100).contains(&offset) {
            return Err(ServiceError::Validation(
                "Load offset must be between -100 and 100",
            ));
        }
        Ok(())
    }

    async fn require_location(
        transaction: &mut Transaction<'_>,
        id: i64,
    ) -> Result<(), ServiceError> {
        if !vnode_locations::vnode_location_exists(transaction, id).await? {
            return Err(ServiceError::NotFound("vNode location not found"));
        }

        Ok(())
    }
}

fn token_context(id: i64, endpoint: &str) -> Context<'_> {
    Context {
        purpose: TOKEN_PURPOSE,
        record_id: id,
        binding: endpoint,
    }
}

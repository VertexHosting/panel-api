use super::{VNode, VNodeService, token_context};
use crate::{
    db::vnodes::{self, credentials},
    permissions::Permission,
    security::secret::SecretString,
    services::{
        context::{AuditEvent, ServiceError, validation},
        sessions::Principal,
    },
};
use serde_json::json;

impl VNodeService {
    pub async fn rotate_vnode_credentials(
        &self,
        principal: &Principal,
        id: i64,
        token: SecretString,
    ) -> Result<VNode, ServiceError> {
        validation::token(&token)?;
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesRotateCredentials)
            .await?;
        let current = self.lock_vnode(&mut transaction, id).await?;

        let encrypted = self.encryption.encrypt(
            &token_context(id, &current.endpoint),
            token.expose().as_bytes(),
        )?;
        let node = vnodes::update_vnode_credentials(&mut transaction, id, &encrypted).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
                    actor: *principal,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.credentials_rotated",
                    details: json!({"key_id": self.encryption.active_key_id()}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(node)
    }

    pub async fn rewrap_vnode_credentials(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<VNode, ServiceError> {
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::VNodesRotateCredentials)
            .await?;
        let current = credentials::lock_vnode_credentials(&mut transaction, id)
            .await?
            .ok_or(ServiceError::NotFound("vNode not found"))?;

        let context = token_context(id, &current.endpoint);
        let plaintext = self
            .encryption
            .decrypt(&context, &current.api_token_encrypted)?;
        let encrypted = self.encryption.encrypt(&context, &plaintext)?;
        let node = vnodes::update_vnode_credentials(&mut transaction, id, &encrypted).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
                    actor: *principal,
                    resource: "vnode",
                    resource_id: id,
                    action: "vnode.credentials_rewrapped",
                    details: json!({"key_id": self.encryption.active_key_id()}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(node)
    }

    /// Check every stored credential before serving; missing/wrong keys fail startup.
    pub async fn verify_credentials(&self) -> Result<usize, ServiceError> {
        let mut after = None;
        let mut count = 0;

        loop {
            let records = credentials::list_vnode_credentials(self.context.pool(), after).await?;

            if records.is_empty() {
                return Ok(count);
            }

            for record in records {
                let context = token_context(record.id, &record.endpoint);
                let plaintext = self
                    .encryption
                    .decrypt(&context, &record.api_token_encrypted)
                    .map_err(|source| ServiceError::StoredCredentials {
                        node_id: record.id,
                        source,
                    })?;

                if plaintext.is_empty()
                    || plaintext.len() > 4096
                    || !plaintext.iter().all(|byte| (0x21..=0x7e).contains(byte))
                {
                    return Err(ServiceError::InvalidStoredToken(record.id));
                }

                after = Some(record.id);
                count += 1;
            }
        }
    }
}

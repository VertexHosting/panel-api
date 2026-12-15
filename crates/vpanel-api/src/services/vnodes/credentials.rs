use super::{VNode, VNodeService, token_context};
use crate::{
    db::vnodes::{credentials, mutations},
    permissions::Permission,
    security::secret::SecretString,
    services::{
        inventory::{Change, Error, validation},
        sessions::Principal,
    },
};
use serde_json::json;

impl VNodeService {
    pub async fn rotate_credentials(
        &self,
        principal: &Principal,
        id: i64,
        token: SecretString,
    ) -> Result<VNode, Error> {
        validation::token(&token)?;
        let (mut transaction, _) = self
            .inventory
            .begin(principal, Permission::VNodesRotateCredentials)
            .await?;
        let current = self.node_in(&mut transaction, id).await?;

        let encrypted = self.encryption.encrypt(
            &token_context(id, &current.endpoint),
            token.expose().as_bytes(),
        )?;
        let node = mutations::credentials(&mut transaction, id, &encrypted).await?;

        self.inventory
            .record(
                &mut transaction,
                Change {
                    actor_id: principal.user_id,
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

    pub async fn rewrap_credentials(&self, principal: &Principal, id: i64) -> Result<VNode, Error> {
        let (mut transaction, _) = self
            .inventory
            .begin(principal, Permission::VNodesRotateCredentials)
            .await?;
        let current = credentials::lock(&mut transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))?;

        let context = token_context(id, &current.endpoint);
        let plaintext = self
            .encryption
            .decrypt(&context, &current.api_token_encrypted)?;
        let encrypted = self.encryption.encrypt(&context, &plaintext)?;
        let node = mutations::credentials(&mut transaction, id, &encrypted).await?;

        self.inventory
            .record(
                &mut transaction,
                Change {
                    actor_id: principal.user_id,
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
    pub async fn verify_credentials(&self) -> Result<usize, Error> {
        let mut after = None;
        let mut count = 0;

        loop {
            let records = credentials::batch(self.inventory.pool(), after).await?;

            if records.is_empty() {
                return Ok(count);
            }

            for record in records {
                let context = token_context(record.id, &record.endpoint);
                let plaintext = self
                    .encryption
                    .decrypt(&context, &record.api_token_encrypted)
                    .map_err(|source| Error::StoredCredentials {
                        node_id: record.id,
                        source,
                    })?;

                if plaintext.is_empty()
                    || plaintext.len() > 4096
                    || !plaintext.iter().all(|byte| (0x21..=0x7e).contains(byte))
                {
                    return Err(Error::InvalidStoredToken(record.id));
                }

                after = Some(record.id);
                count += 1;
            }
        }
    }
}

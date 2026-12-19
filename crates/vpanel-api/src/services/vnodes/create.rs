use super::{VNode, VNodeService, require_location, token_context};
use crate::{
    db::vnodes::mutations,
    permissions::Permission,
    security::secret::SecretString,
    services::{
        context::{Change, Error, validation},
        sessions::Principal,
    },
};
use serde_json::json;

pub struct Input {
    pub location_id: i64,
    pub label: String,
    pub description: Option<String>,
    pub endpoint: String,
    pub api_token: SecretString,
    pub maintenance_mode: bool,
    pub load_offset: i16,
    pub accepts_deployments: bool,
}

impl VNodeService {
    pub async fn create(&self, principal: &Principal, input: Input) -> Result<VNode, Error> {
        // 1. Validate input, including private-network checks before opening the transaction.
        let label = validation::label(&input.label)?;
        let description = validation::description(input.description)?;
        super::validate_load_offset(input.load_offset)?;
        let endpoint = validation::endpoint(&input.endpoint).await?;
        validation::token(&input.api_token)?;

        // 2. Re-authorize and encrypt for this exact record and endpoint.
        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::VNodesCreate)
            .await?;
        require_location(&mut transaction, input.location_id).await?;

        let id = self.context.next_id()?;
        let encrypted = self.encryption.encrypt(
            &token_context(id, &endpoint),
            input.api_token.expose().as_bytes(),
        )?;

        let node = mutations::create(
            &mut transaction,
            mutations::NewVNode {
                id,
                actor_id: principal.user_id(),
                metadata: mutations::Input {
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
        self.context.record(&mut transaction, Change {
            actor: *principal, resource: "vnode", resource_id: id,
            action: "vnode.created", details: json!({"location_id": input.location_id.to_string(), "endpoint": endpoint, "label": label, "load_offset": input.load_offset, "accepts_deployments": input.accepts_deployments}),
        }).await?;

        transaction.commit().await?;

        Ok(node)
    }
}

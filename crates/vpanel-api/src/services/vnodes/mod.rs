pub mod create;
mod credentials;
pub mod instances;
pub mod metrics;
pub mod monitoring;
pub mod networking;
pub(crate) mod transport;
pub mod update;

use crate::{
    db::{Transaction, vnode_locations, vnodes},
    services::{
        encryption::{Context, EncryptionService},
        inventory::{Error, InventoryService},
    },
};

pub use vnodes::VNode;

// This identifier is authenticated with persisted ciphertext; never rename it.
// damn there go my plans for today
const TOKEN_PURPOSE: &str = "vnodes.api_token";

#[derive(Clone)]
pub struct VNodeService {
    inventory: InventoryService,
    encryption: EncryptionService,
    monitor: monitoring::Monitor,
}

impl VNodeService {
    pub fn new(inventory: InventoryService, encryption: EncryptionService) -> Self {
        Self {
            inventory,
            encryption,
            monitor: monitoring::Monitor::new(),
        }
    }

    pub async fn list(
        &self,
        before: Option<i64>,
        limit: i64,
        location_id: Option<i64>,
        maintenance_mode: Option<bool>,
    ) -> Result<Vec<VNode>, Error> {
        Ok(vnodes::list(
            self.inventory.pool(),
            before,
            limit,
            location_id,
            maintenance_mode,
        )
        .await?)
    }

    pub async fn get(&self, id: i64) -> Result<VNode, Error> {
        vnodes::get(self.inventory.pool(), id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))
    }

    async fn node_in(&self, transaction: &mut Transaction<'_>, id: i64) -> Result<VNode, Error> {
        vnodes::lock(transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode not found"))
    }
}

fn token_context(id: i64, endpoint: &str) -> Context<'_> {
    Context {
        purpose: TOKEN_PURPOSE,
        record_id: id,
        binding: endpoint,
    }
}

async fn require_location(transaction: &mut Transaction<'_>, id: i64) -> Result<(), Error> {
    if !vnode_locations::mutations::exists(transaction, id).await? {
        return Err(Error::NotFound("vNode location not found"));
    }

    Ok(())
}

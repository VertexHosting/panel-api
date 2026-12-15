pub mod create;
pub mod update;

use crate::{
    db::vnode_locations,
    services::inventory::{Error, InventoryService},
};

pub use vnode_locations::Location;

#[derive(Clone)]
pub struct LocationService {
    inventory: InventoryService,
}

impl LocationService {
    pub fn new(inventory: InventoryService) -> Self {
        Self { inventory }
    }

    pub async fn list(&self, before: Option<i64>, limit: i64) -> Result<Vec<Location>, Error> {
        Ok(vnode_locations::list(self.inventory.pool(), before, limit).await?)
    }

    pub async fn get(&self, id: i64) -> Result<Location, Error> {
        vnode_locations::get(self.inventory.pool(), id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))
    }
}

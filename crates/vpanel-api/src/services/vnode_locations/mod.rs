pub mod create;
pub mod update;

use crate::{
    db::vnode_locations,
    services::context::{Error, ServiceContext},
};

pub use vnode_locations::Location;

#[derive(Clone)]
pub struct LocationService {
    context: ServiceContext,
}

impl LocationService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list(&self, before: Option<i64>, limit: i64) -> Result<Vec<Location>, Error> {
        Ok(vnode_locations::list(self.context.pool(), before, limit).await?)
    }

    pub async fn get(&self, id: i64) -> Result<Location, Error> {
        vnode_locations::get(self.context.pool(), id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))
    }
}

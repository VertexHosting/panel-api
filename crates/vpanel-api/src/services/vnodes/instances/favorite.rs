use crate::services::access::Actor;
use crate::services::vnodes::VNodeService;
use crate::services::inventory::Error;
use crate::db::instances;
use crate::services::vnodes::instances::Scope;

pub struct Input {
    pub fav: bool,
    pub instance_id: i64,
}

impl VNodeService {
    pub async fn favorite_instance(
        &self,
        actor: Actor,
        input: Input,
    ) -> Result<(), Error> {
        self.instance(&actor, Scope::Workspace, input.instance_id)
            .await?;

        instances::favorite(
            self.inventory.pool(),
            input.fav,
            actor.principal.user_id,
            input.instance_id,
        )
            .await?;

        Ok(())
    }
}
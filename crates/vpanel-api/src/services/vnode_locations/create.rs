use super::{Location, LocationService};
use crate::{
    db::vnode_locations::mutations,
    permissions::Permission,
    services::{
        inventory::{Change, Error, validation},
        sessions::Principal,
    },
};
use serde_json::json;

pub struct Input {
    pub label: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub slug: String,
}

impl LocationService {
    pub async fn create(&self, principal: &Principal, input: Input) -> Result<Location, Error> {
        let label = validation::label(&input.label)?;
        let description = validation::description(input.description)?;
        let color = validation::color(input.color_hex)?;
        let slug = validation::slug(&input.slug)?;

        let (mut transaction, _) = self
            .inventory
            .begin(principal, Permission::LocationsCreate)
            .await?;
        let id = self.inventory.next_id()?;

        let location = mutations::create(
            &mut transaction,
            id,
            principal.user_id,
            mutations::Input {
                label: &label,
                description: description.as_deref(),
                color_hex: color.as_deref(),
                slug: &slug,
            },
        )
        .await?;

        self.inventory
            .record(
                &mut transaction,
                Change {
                    actor_id: principal.user_id,
                    resource: "vnode_location",
                    resource_id: id,
                    action: "location.created",
                    details: json!({"label": label, "slug": slug}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(location)
    }
}

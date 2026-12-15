use super::{Location, LocationService};
use crate::{
    db::vnode_locations::{self, mutations},
    permissions::Permission,
    services::{
        inventory::{Change, Error, validation},
        sessions::Principal,
    },
    types::patch::Patch,
};
use serde_json::json;

pub struct Input {
    pub label: Option<String>,
    pub description: Patch<String>,
    pub color_hex: Patch<String>,
    pub slug: Option<String>,
}

impl LocationService {
    pub async fn update(
        &self,
        principal: &Principal,
        id: i64,
        input: Input,
    ) -> Result<Location, Error> {
        if input.label.is_none()
            && input.slug.is_none()
            && !input.description.changed()
            && !input.color_hex.changed()
        {
            return Err(Error::Validation(
                "Provide at least one location field to update",
            ));
        }

        let (mut transaction, _) = self
            .inventory
            .begin(principal, Permission::LocationsUpdate)
            .await?;
        let current = vnode_locations::lock(&mut transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))?;

        let label = input
            .label
            .as_deref()
            .map(validation::label)
            .transpose()?
            .unwrap_or(current.label);
        let description = validation::description(input.description.resolve(current.description))?;
        let color = validation::color(input.color_hex.resolve(current.color_hex))?;
        let slug = input
            .slug
            .as_deref()
            .map(validation::slug)
            .transpose()?
            .unwrap_or(current.slug);

        let location = mutations::update(
            &mut transaction,
            id,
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
                    action: "location.updated",
                    details: json!({"label": label, "slug": slug}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(location)
    }

    pub async fn delete(&self, principal: &Principal, id: i64) -> Result<(), Error> {
        let (mut transaction, _) = self
            .inventory
            .begin(principal, Permission::LocationsDelete)
            .await?;
        let current = vnode_locations::lock(&mut transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))?;

        mutations::delete(&mut transaction, id).await?;

        self.inventory
            .record(
                &mut transaction,
                Change {
                    actor_id: principal.user_id,
                    resource: "vnode_location",
                    resource_id: id,
                    action: "location.deleted",
                    details: json!({"label": current.label, "slug": current.slug}),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(())
    }
}

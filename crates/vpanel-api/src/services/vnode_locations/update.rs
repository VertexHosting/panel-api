use super::{Location, LocationService};
use crate::{
    db::vnode_locations::{self, mutations},
    permissions::Permission,
    services::{
        context::{Change, Error},
        sessions::Principal,
    },
    types::patch::Patch,
};
use serde_json::json;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub label: Option<String>,
    #[serde(default)]
    pub description: Patch<String>,
    #[serde(default)]
    pub color_hex: Patch<String>,
    pub slug: Option<String>,
    #[serde(default)]
    pub country_code: Patch<String>,
    #[serde(default)]
    pub city: Patch<String>,
    #[serde(default)]
    pub region: Patch<String>,
    #[serde(default)]
    pub latitude: Patch<f64>,
    #[serde(default)]
    pub longitude: Patch<f64>,
    #[serde(default)]
    pub timezone: Patch<String>,
    #[serde(default)]
    pub provider: Patch<String>,
    #[serde(default)]
    pub datacenter: Patch<String>,
    pub is_public: Option<bool>,
    pub accepts_deployments: Option<bool>,
    pub position: Option<i32>,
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
            && !input.country_code.changed()
            && !input.city.changed()
            && !input.region.changed()
            && !input.latitude.changed()
            && !input.longitude.changed()
            && !input.timezone.changed()
            && !input.provider.changed()
            && !input.datacenter.changed()
            && input.is_public.is_none()
            && input.accepts_deployments.is_none()
            && input.position.is_none()
        {
            return Err(Error::Validation(
                "Provide at least one location field to update",
            ));
        }

        if let Patch::Set(ref zone) = input.timezone {
            self.validate_timezone(Some(zone.trim())).await?;
        }
        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::LocationsUpdate)
            .await?;
        let current = vnode_locations::lock(&mut transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))?;

        let input = super::create::Input {
            label: input.label.unwrap_or(current.label),
            slug: input.slug.unwrap_or(current.slug),
            description: input.description.resolve(current.description),
            color_hex: input.color_hex.resolve(current.color_hex),
            country_code: input.country_code.resolve(current.country_code),
            city: input.city.resolve(current.city),
            region: input.region.resolve(current.region),
            latitude: input.latitude.resolve(current.latitude),
            longitude: input.longitude.resolve(current.longitude),
            timezone: input.timezone.resolve(current.timezone),
            provider: input.provider.resolve(current.provider),
            datacenter: input.datacenter.resolve(current.datacenter),
            is_public: input.is_public.unwrap_or(current.is_public),
            accepts_deployments: input
                .accepts_deployments
                .unwrap_or(current.accepts_deployments),
            position: input.position.unwrap_or(current.position),
        }
        .validate()?;

        let location = mutations::update(&mut transaction, id, input).await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
                    resource: "vnode_location",
                    resource_id: id,
                    action: "location.updated",
                    details: json!({
                        "label": location.label,
                        "slug": location.slug,
                        "is_public": location.is_public,
                        "accepts_deployments": location.accepts_deployments,
                    }),
                },
            )
            .await?;

        transaction.commit().await?;

        Ok(location)
    }

    pub async fn delete(&self, principal: &Principal, id: i64) -> Result<(), Error> {
        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::LocationsDelete)
            .await?;
        let current = vnode_locations::lock(&mut transaction, id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))?;

        mutations::delete(&mut transaction, id).await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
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

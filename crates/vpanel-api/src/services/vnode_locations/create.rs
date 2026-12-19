use super::{Location, LocationService};
use crate::{
    db::vnode_locations::mutations,
    permissions::Permission,
    services::{
        context::{Change, Error, validation},
        sessions::Principal,
    },
};
use serde_json::json;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub label: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub slug: String,
    pub country_code: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub timezone: Option<String>,
    pub provider: Option<String>,
    pub datacenter: Option<String>,
    #[serde(default)]
    pub is_public: bool,
    #[serde(default = "default_accepts_deployments")]
    pub accepts_deployments: bool,
    #[serde(default)]
    pub position: i32,
}

fn default_accepts_deployments() -> bool {
    true
}

impl Input {
    pub(super) fn validate(self) -> Result<mutations::Input, Error> {
        match (self.latitude, self.longitude) {
            (None, None) => {}
            (Some(lat), Some(lon))
                if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) => {}
            _ => {
                return Err(Error::Validation(
                    "Provide both latitude (−90 to 90) and longitude (−180 to 180), or neither",
                ));
            }
        }
        if self.position < 0 {
            return Err(Error::Validation(
                "Location position must be zero or greater",
            ));
        }

        Ok(mutations::Input {
            label: validation::label(&self.label)?,
            description: validation::description(self.description)?,
            color_hex: validation::color(self.color_hex)?,
            slug: validation::slug(&self.slug)?,
            country_code: super::country_code(self.country_code)?,
            city: super::short_text(self.city)?,
            region: super::short_text(self.region)?,
            latitude: self.latitude,
            longitude: self.longitude,
            timezone: super::short_text(self.timezone)?,
            provider: super::short_text(self.provider)?,
            datacenter: super::short_text(self.datacenter)?,
            is_public: self.is_public,
            accepts_deployments: self.accepts_deployments,
            position: self.position,
        })
    }
}

impl LocationService {
    pub async fn create(&self, principal: &Principal, input: Input) -> Result<Location, Error> {
        let input = input.validate()?;
        self.validate_timezone(input.timezone.as_deref()).await?;

        let (mut transaction, _) = self
            .context
            .begin(principal, Permission::LocationsCreate)
            .await?;
        let id = self.context.next_id()?;

        let location = mutations::create(&mut transaction, id, principal.user_id(), input).await?;

        self.context
            .record(
                &mut transaction,
                Change {
                    actor: *principal,
                    resource: "vnode_location",
                    resource_id: id,
                    action: "location.created",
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
}

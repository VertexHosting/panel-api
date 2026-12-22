use crate::{
    db::vnode_locations,
    permissions::Permission,
    services::{
        context::{AuditEvent, ServiceContext, ServiceError, validation},
        sessions::Principal,
    },
    types::patch::Patch,
};
use serde_json::json;

pub use vnode_locations::{Location, PublicLocation};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateVNodeLocationInput {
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

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateVNodeLocationInput {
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

#[derive(Clone)]
pub struct VNodeLocationService {
    context: ServiceContext,
}

impl VNodeLocationService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list_vnode_locations(
        &self,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<Location>, ServiceError> {
        Ok(vnode_locations::list_vnode_locations(self.context.pool(), before, limit).await?)
    }

    pub async fn get_vnode_location(&self, id: i64) -> Result<Location, ServiceError> {
        vnode_locations::get_vnode_location(self.context.pool(), id)
            .await?
            .ok_or(ServiceError::NotFound("vNode location not found"))
    }

    pub async fn list_public_locations(
        &self,
        before: Option<i64>,
        limit: i64,
        country: Option<String>,
        city: Option<String>,
    ) -> Result<Vec<PublicLocation>, ServiceError> {
        let country = country_code(country)?;
        let city = short_text(city)?;
        Ok(vnode_locations::list_public_locations(
            self.context.pool(),
            before,
            limit,
            country.as_deref(),
            city.as_deref(),
        )
        .await?)
    }

    pub async fn create_vnode_location(
        &self,
        principal: &Principal,
        input: CreateVNodeLocationInput,
    ) -> Result<Location, ServiceError> {
        let input = input.validate()?;
        self.validate_timezone(input.timezone.as_deref()).await?;

        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::LocationsCreate)
            .await?;
        let id = self.context.next_id()?;

        let location = vnode_locations::create_vnode_location(
            &mut transaction,
            id,
            principal.user_id(),
            input,
        )
        .await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    pub async fn update_vnode_location(
        &self,
        principal: &Principal,
        id: i64,
        input: UpdateVNodeLocationInput,
    ) -> Result<Location, ServiceError> {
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
            return Err(ServiceError::Validation(
                "Provide at least one location field to update",
            ));
        }

        if let Patch::Set(ref zone) = input.timezone {
            self.validate_timezone(Some(zone.trim())).await?;
        }
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::LocationsUpdate)
            .await?;
        let current = vnode_locations::lock_vnode_location(&mut transaction, id)
            .await?
            .ok_or(ServiceError::NotFound("vNode location not found"))?;

        let input = CreateVNodeLocationInput {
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

        let location = vnode_locations::update_vnode_location(&mut transaction, id, input).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    pub async fn delete_vnode_location(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<(), ServiceError> {
        let (mut transaction, _) = self
            .context
            .access
            .begin_admin_transaction(principal, Permission::LocationsDelete)
            .await?;
        let current = vnode_locations::lock_vnode_location(&mut transaction, id)
            .await?
            .ok_or(ServiceError::NotFound("vNode location not found"))?;

        vnode_locations::delete_vnode_location(&mut transaction, id).await?;

        self.context
            .record_audit_event(
                &mut transaction,
                AuditEvent {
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

    async fn validate_timezone(&self, name: Option<&str>) -> Result<(), ServiceError> {
        if let Some(name) = name
            && (name.len() > 100
                || !vnode_locations::timezone_exists(self.context.pool(), name).await?)
        {
            return Err(ServiceError::Validation(
                "Use a time zone such as Europe/Berlin or UTC",
            ));
        }
        Ok(())
    }
}

impl CreateVNodeLocationInput {
    fn validate(self) -> Result<vnode_locations::LocationFields, ServiceError> {
        match (self.latitude, self.longitude) {
            (None, None) => {}
            (Some(lat), Some(lon))
                if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) => {}
            _ => {
                return Err(ServiceError::Validation(
                    "Provide both latitude (−90 to 90) and longitude (−180 to 180), or neither",
                ));
            }
        }
        if self.position < 0 {
            return Err(ServiceError::Validation(
                "Location position must be zero or greater",
            ));
        }

        Ok(vnode_locations::LocationFields {
            label: validation::label(&self.label)?,
            description: validation::description(self.description)?,
            color_hex: validation::color(self.color_hex)?,
            slug: validation::slug(&self.slug)?,
            country_code: country_code(self.country_code)?,
            city: short_text(self.city)?,
            region: short_text(self.region)?,
            latitude: self.latitude,
            longitude: self.longitude,
            timezone: short_text(self.timezone)?,
            provider: short_text(self.provider)?,
            datacenter: short_text(self.datacenter)?,
            is_public: self.is_public,
            accepts_deployments: self.accepts_deployments,
            position: self.position,
        })
    }
}

fn short_text(value: Option<String>) -> Result<Option<String>, ServiceError> {
    let Some(value) = value else { return Ok(None) };
    let value = value.trim();
    if !(1..=100).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(ServiceError::Validation(
            "Use 1–100 characters for location details, or clear the field",
        ));
    }
    Ok(Some(value.to_owned()))
}

fn country_code(value: Option<String>) -> Result<Option<String>, ServiceError> {
    let Some(code) = value else { return Ok(None) };
    let code = code.trim();
    if code.len() != 2 || !code.bytes().all(|c| c.is_ascii_alphabetic()) {
        return Err(ServiceError::Validation(
            "Use a two-letter country code such as DE",
        ));
    }
    Ok(Some(code.to_ascii_uppercase()))
}

fn default_accepts_deployments() -> bool {
    true
}

use crate::services::vnode_locations::Location;
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct Output {
    pub id: String,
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
    pub is_public: bool,
    pub accepts_deployments: bool,
    pub position: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_eligible_nodes: Option<bool>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<Location> for Output {
    fn from(entity: Location) -> Self {
        Self {
            id: entity.id.to_string(),
            label: entity.label,
            description: entity.description,
            color_hex: entity.color_hex,
            slug: entity.slug,
            country_code: entity.country_code,
            city: entity.city,
            region: entity.region,
            latitude: entity.latitude,
            longitude: entity.longitude,
            timezone: entity.timezone,
            provider: entity.provider,
            datacenter: entity.datacenter,
            is_public: entity.is_public,
            accepts_deployments: entity.accepts_deployments,
            position: entity.position,
            has_eligible_nodes: entity.has_eligible_nodes,
            created_by: entity.created_by.map(|id| id.to_string()),
            created_at: entity.created_at,
            updated_at: entity.updated_at,
        }
    }
}

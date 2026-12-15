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
            created_by: entity.created_by.map(|id| id.to_string()),
            created_at: entity.created_at,
            updated_at: entity.updated_at,
        }
    }
}

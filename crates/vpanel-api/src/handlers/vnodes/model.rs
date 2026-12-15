use crate::services::vnodes::VNode;
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct Output {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<crate::services::vnodes::monitoring::Health>,
    pub id: String,
    pub location_id: String,
    pub label: String,
    pub description: Option<String>,
    pub endpoint: String,
    pub maintenance_mode: bool,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<VNode> for Output {
    fn from(entity: VNode) -> Self {
        Self {
            health: None,
            id: entity.id.to_string(),
            location_id: entity.location_id.to_string(),
            label: entity.label,
            description: entity.description,
            endpoint: entity.endpoint,
            maintenance_mode: entity.maintenance_mode,
            created_by: entity.created_by.map(|id| id.to_string()),
            created_at: entity.created_at,
            updated_at: entity.updated_at,
        }
    }
}

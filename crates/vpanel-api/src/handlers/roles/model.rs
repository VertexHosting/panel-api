use crate::{
    permissions::{Bitfield, role::Kind},
    services::roles::Role,
};
use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct Output {
    id: String,
    name: String,
    description: Option<String>,
    color_hex: Option<String>,
    kind: Kind,
    position: i32,
    permissions: Bitfield,
    instance_permissions: Bitfield,
    created_by: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<Role> for Output {
    fn from(role: Role) -> Self {
        Self {
            id: role.id.to_string(),
            name: role.name,
            description: role.description,
            color_hex: role.color_hex,
            kind: role.kind,
            position: role.position,
            permissions: role.permissions,
            instance_permissions: role.instance_permissions,
            created_by: role.created_by.map(|id| id.to_string()),
            created_at: role.created_at,
            updated_at: role.updated_at,
        }
    }
}

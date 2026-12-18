use super::Error;
use crate::{
    db::roles,
    permissions::{Bitfield, role::Kind},
};
use chrono::{DateTime, Utc};

pub struct Role {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub kind: Kind,
    pub position: i32,
    pub permissions: Bitfield,
    pub instance_permissions: Bitfield,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl TryFrom<roles::Role> for Role {
    type Error = Error;

    fn try_from(role: roles::Role) -> Result<Self, Error> {
        let permissions = role.permissions.parse().map_err(Error::StoredPermissions)?;
        let kind = Kind::parse(&role.kind).ok_or(Error::StoredRoleKind)?;

        Ok(Self {
            id: role.id,
            name: role.name,
            description: role.description,
            color_hex: role.color_hex,
            kind,
            position: role.position,
            permissions,
            instance_permissions: role
                .instance_permissions
                .parse()
                .map_err(Error::StoredPermissions)?,
            created_by: role.created_by,
            created_at: role.created_at,
            updated_at: role.updated_at,
        })
    }
}

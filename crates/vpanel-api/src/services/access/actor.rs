use super::Error;
use crate::{
    db::roles::Role,
    permissions::{Bitfield, Permission, role::Kind, workspaces},
    services::sessions::Principal,
};

#[derive(Clone)]
pub struct Grant {
    pub id: i64,
    pub position: i32,
    pub kind: Kind,
    pub permissions: Bitfield,
    pub instance_permissions: Bitfield,
}

#[derive(Clone)]
pub struct MemberAccess {
    pub user_id: i64,
    pub roles: Vec<Grant>,
    pub granted: Bitfield,
    pub effective: Bitfield,
    pub granted_instances: Bitfield,
    pub effective_instances: Bitfield,
    pub highest_position: i32,
    pub is_owner: bool,
}

impl MemberAccess {
    pub(crate) fn from_roles(user_id: i64, roles: Vec<Role>) -> Result<Self, Error> {
        let mut granted = Bitfield::default();
        let mut granted_instances = Bitfield::default();
        let mut grants = Vec::with_capacity(roles.len());

        for role in roles {
            let permissions: Bitfield =
                role.permissions.parse().map_err(Error::StoredPermissions)?;
            let instance_permissions: Bitfield = role
                .instance_permissions
                .parse()
                .map_err(Error::StoredPermissions)?;
            let kind = Kind::parse(&role.kind).ok_or(Error::StoredRoleKind)?;

            granted.include(&permissions);
            granted_instances.include(&instance_permissions);
            grants.push(Grant {
                id: role.id,
                position: role.position,
                kind,
                permissions,
                instance_permissions,
            });
        }

        let highest_position = grants
            .iter()
            .map(|role| role.position)
            .min()
            .ok_or(Error::Uninitialized)?;
        let is_owner = grants.iter().any(|role| role.kind == Kind::Owner);

        let (effective, effective_instances) = if granted.contains(Permission::Administrator) {
            (Bitfield::all(), workspaces::guest())
        } else {
            let mut instances = granted_instances.clone();
            instances.intersect(&workspaces::guest());
            (granted.clone(), workspaces::normalize(instances))
        };

        Ok(Self {
            user_id,
            roles: grants,
            granted,
            effective,
            granted_instances,
            effective_instances,
            highest_position,
            is_owner,
        })
    }
}

#[derive(Clone)]
pub struct Actor {
    pub principal: Principal,
    pub access: MemberAccess,
}

impl Actor {
    pub fn require(&self, permission: Permission) -> Result<(), Error> {
        self.require_bit(permission as u16)
    }

    pub fn require_bit(&self, bit: u16) -> Result<(), Error> {
        if !self.access.effective.contains_bit(bit) {
            return Err(Error::Forbidden("Missing required permission"));
        }

        Ok(())
    }

    pub fn ensure_below(&self, position: i32) -> Result<(), Error> {
        if position <= self.access.highest_position {
            return Err(Error::Forbidden(
                "You can only manage roles and members below your highest role",
            ));
        }

        Ok(())
    }

    pub fn ensure_instance_grantable(&self, permissions: &Bitfield) -> Result<(), Error> {
        if !workspaces::guest().contains_all(permissions) {
            return Err(Error::Validation(
                "Unknown or admin-only instance permission",
            ));
        }

        if !self.access.effective_instances.contains_all(permissions) {
            return Err(Error::Forbidden(
                "You cannot grant instance permissions you do not have",
            ));
        }

        Ok(())
    }

    pub fn ensure_grantable(&self, permissions: &Bitfield) -> Result<(), Error> {
        if !self.access.effective.contains_all(permissions) {
            return Err(Error::Forbidden(
                "You cannot manage permissions you do not have",
            ));
        }

        Ok(())
    }
}

use super::AccessError;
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
    pub user_id: Option<i64>,
    pub roles: Vec<Grant>,
    pub granted: Bitfield,
    pub effective: Bitfield,
    pub granted_instances: Bitfield,
    pub effective_instances: Bitfield,
    pub highest_position: i32,
    pub is_owner: bool,
}

#[derive(Clone)]
pub struct Actor {
    pub principal: Principal,
    pub access: MemberAccess,
}

impl MemberAccess {
    pub(crate) fn from_roles(user_id: i64, roles: Vec<Role>) -> Result<Self, AccessError> {
        let mut granted = Bitfield::default();
        let mut granted_instances = Bitfield::default();
        let mut grants = Vec::with_capacity(roles.len());

        for role in roles {
            let permissions: Bitfield = role
                .permissions
                .parse()
                .map_err(AccessError::StoredPermissions)?;
            let instance_permissions: Bitfield = role
                .instance_permissions
                .parse()
                .map_err(AccessError::StoredPermissions)?;
            let kind = Kind::parse(&role.kind).ok_or(AccessError::StoredRoleKind)?;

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
            .ok_or(AccessError::Uninitialized)?;
        let is_owner = grants.iter().any(|role| role.kind == Kind::Owner);

        let (effective, effective_instances) = if granted.contains(Permission::Administrator) {
            (Bitfield::all(), workspaces::guest())
        } else {
            let mut instances = granted_instances.clone();
            instances.intersect(&workspaces::guest());
            (granted.clone(), workspaces::normalize(instances))
        };

        Ok(Self {
            user_id: Some(user_id),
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

impl Actor {
    // All entry points, including reauthorization of a pending menu import or
    // an open console, apply the same ceiling after resolving current roles.
    pub(super) fn from_token(
        principal: crate::services::sessions::UserSession,
        roles: Vec<Role>,
        scope: &crate::db::sessions::TokenScope,
    ) -> Result<Self, AccessError> {
        let mut access = MemberAccess::from_roles(principal.user_id, roles)?;
        match (&scope.key_permissions, &scope.key_instance_permissions) {
            (None, None) => {}
            (Some(panel), Some(guest)) => {
                if !access.effective.contains(Permission::ApiKeysCreate) {
                    return Err(AccessError::Forbidden(
                        "API key access has been disabled for this account",
                    ));
                }
                let panel: Bitfield = panel.parse().map_err(AccessError::StoredPermissions)?;
                let guest: Bitfield = guest.parse().map_err(AccessError::StoredPermissions)?;
                access.effective.intersect(&panel);
                access.effective_instances.intersect(&guest);
                access.effective_instances = workspaces::normalize(access.effective_instances);
                access.granted.intersect(&panel);
                access.granted_instances.intersect(&guest);
                access.is_owner = false;
                for grant in &mut access.roles {
                    grant.permissions.intersect(&panel);
                    grant.instance_permissions.intersect(&guest);
                }
            }
            _ => return Err(AccessError::Unauthorized),
        }
        Ok(Self {
            principal: Principal::User(principal),
            access,
        })
    }

    pub(super) fn from_panel_key(
        grant: &crate::db::panel_api_keys::Grant,
    ) -> Result<Self, AccessError> {
        let mask: Bitfield = grant
            .permissions
            .parse()
            .map_err(AccessError::StoredPermissions)?;
        if !crate::services::api_keys::valid_panel_mask(&mask) {
            return Err(AccessError::Unauthorized);
        }
        Ok(Self {
            principal: Principal::PanelKey(grant.id),
            access: MemberAccess {
                user_id: None,
                roles: Vec::new(),
                granted: mask.clone(),
                effective: mask,
                granted_instances: Bitfield::default(),
                effective_instances: Bitfield::default(),
                highest_position: i32::MAX,
                is_owner: false,
            },
        })
    }

    pub fn require(&self, permission: Permission) -> Result<(), AccessError> {
        self.require_bit(permission as u16)
    }

    pub fn require_bit(&self, bit: u16) -> Result<(), AccessError> {
        if !self.access.effective.contains_bit(bit) {
            return Err(AccessError::Forbidden("Missing required permission"));
        }

        Ok(())
    }

    pub fn ensure_can_create_user(&self) -> Result<(), AccessError> {
        let everyone = self
            .access
            .roles
            .iter()
            .find(|role| role.kind == Kind::Everyone)
            .ok_or(AccessError::Uninitialized)?;
        self.ensure_below(everyone.position)
    }

    pub fn ensure_below(&self, position: i32) -> Result<(), AccessError> {
        if position <= self.access.highest_position {
            return Err(AccessError::Forbidden(
                "You can only manage roles and members below your highest role",
            ));
        }

        Ok(())
    }

    pub fn ensure_instance_grantable(&self, permissions: &Bitfield) -> Result<(), AccessError> {
        if !workspaces::guest().contains_all(permissions) {
            return Err(AccessError::Validation(
                "Unknown or admin-only instance permission",
            ));
        }

        if !self.access.effective_instances.contains_all(permissions) {
            return Err(AccessError::Forbidden(
                "You cannot grant instance permissions you do not have",
            ));
        }

        Ok(())
    }

    pub fn ensure_grantable(&self, permissions: &Bitfield) -> Result<(), AccessError> {
        if !self.access.effective.contains_all(permissions) {
            return Err(AccessError::Forbidden(
                "You cannot manage permissions you do not have",
            ));
        }

        Ok(())
    }
}

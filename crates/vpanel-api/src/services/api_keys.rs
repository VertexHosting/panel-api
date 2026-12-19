use super::{access::AccessService, ids::IdService, profile::ProfileService};
use crate::{
    db::{
        audit,
        auth::{
            api_keys::{self, ApiKey, NewKey},
            panel_api_keys, users,
        },
        roles,
    },
    permissions::{Bitfield, Permission, catalog, workspaces},
    security::tokens::Token,
    services::{
        access::{self, Actor},
        auth::{Error, ensure_available, validation},
        sessions::Principal,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;

pub struct ApiKeyService {
    pool: PgPool,
    ids: IdService,
    access: AccessService,
    profile: ProfileService,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Personal,
    Panel,
}

impl Scope {
    fn check(self, actor: &Actor, action: Option<Permission>) -> Result<(), Error> {
        actor.principal.session()?;
        if self == Self::Panel {
            actor.require(Permission::AdminAccess)?;
            actor.require(Permission::PanelApiKeysView)?;
        }
        if let Some(permission) = action {
            actor.require(permission)?;
        }
        Ok(())
    }

    fn create_permission(self) -> Permission {
        match self {
            Self::Personal => Permission::ApiKeysCreate,
            Self::Panel => Permission::PanelApiKeysCreate,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    name: String,
    current_password: String,
    expires_in_days: Option<i32>,
    #[serde(default)]
    permissions: Bitfield,
    #[serde(default)]
    instance_permissions: Bitfield,
}

#[derive(Serialize)]
pub struct Keys {
    keys: Vec<ApiKey>,
    catalog: Vec<catalog::Output>,
}

#[derive(Serialize)]
pub struct Issued {
    key: ApiKey,
    token: String,
}

// Only expose permissions for the routes available to keys. In particular
// never delegate Administrator, key creation, role or account management.
fn supported(scope: Scope) -> impl Iterator<Item = &'static catalog::Definition> {
    catalog::ALL.iter().filter(move |d| {
        d.available
            && !(scope == Scope::Panel && matches!(d.permission, Permission::ProfileView))
            && (matches!(
                d.permission,
                Permission::ProfileView
                    | Permission::PermissionsViewCatalog
                    | Permission::AdminAccess
                    | Permission::UsersView
                    | Permission::UsersCreate
                    | Permission::AuditLogView
            ) || ["locations.", "vnodes.", "instances.", "blueprints."]
                .iter()
                .any(|prefix| d.name.starts_with(prefix)))
    })
}

fn allowed_mask(scope: Scope) -> Bitfield {
    let mut allowed = Bitfield::default();
    for def in supported(scope) {
        allowed.include(&Bitfield::flag(def.permission));
    }
    allowed
}

pub(super) fn valid_panel_mask(mask: &Bitfield) -> bool {
    mask.contains(Permission::AdminAccess) && allowed_mask(Scope::Panel).contains_all(mask)
}

fn validate_scopes(
    scope: Scope,
    actor: &Actor,
    panel: &Bitfield,
    guest: &Bitfield,
) -> Result<(), Error> {
    let empty = Bitfield::default();
    if guest == &empty && (panel == &empty || panel == &Bitfield::flag(Permission::AdminAccess)) {
        return Err(Error::Validation("Choose at least one action for the key"));
    }
    if scope == Scope::Panel && (guest != &empty || !panel.contains(Permission::AdminAccess)) {
        return Err(Error::Validation(
            "Panel keys require admin access and only support panel-wide permissions",
        ));
    }
    let allowed = allowed_mask(scope);
    if !allowed.contains_all(panel) || !allowed.contains_all(guest) {
        return Err(Error::Validation("Unsupported API key permission"));
    }
    let mut personal = Bitfield::flag(Permission::ProfileView);
    personal.include(&Bitfield::flag(Permission::PermissionsViewCatalog));
    if !personal.contains_all(panel) && !panel.contains(Permission::AdminAccess) {
        return Err(Error::Validation(
            "Include admin access for panel-wide permissions",
        ));
    }
    actor.ensure_grantable(panel)?;
    if scope == Scope::Panel && panel.contains(Permission::UsersCreate) {
        actor.ensure_can_create_user()?;
    }
    actor.ensure_instance_grantable(guest)?;
    workspaces::validate(guest)?;
    Ok(())
}

impl ApiKeyService {
    pub fn new(
        pool: PgPool,
        ids: IdService,
        access: AccessService,
        profile: ProfileService,
    ) -> Self {
        Self {
            pool,
            ids,
            access,
            profile,
        }
    }

    pub async fn list(&self, actor: &Actor, scope: Scope) -> Result<Keys, Error> {
        scope.check(actor, None)?;
        let keys = match scope {
            Scope::Personal => {
                api_keys::list(&self.pool, actor.principal.session()?.user_id).await?
            }
            Scope::Panel => panel_api_keys::list(&self.pool).await?,
        };
        // Keep old grants readable for revocation after a role change without
        // exposing the whole permission catalog through the account page.
        let mut visible = Bitfield::default();
        if actor.access.effective.contains(scope.create_permission()) {
            visible.include(&actor.access.effective);
            if scope == Scope::Personal {
                visible.include(&actor.access.effective_instances);
            }
        }
        for key in &keys {
            for value in [&key.permissions, &key.instance_permissions] {
                visible.include(&value.parse().map_err(access::Error::StoredPermissions)?);
            }
        }
        let catalog = supported(scope)
            .filter(|item| visible.contains(item.permission))
            .map(catalog::Definition::output)
            .collect();
        Ok(Keys { keys, catalog })
    }

    pub async fn create(
        &self,
        actor: &Actor,
        scope: Scope,
        input: Create,
    ) -> Result<Issued, Error> {
        scope.check(actor, Some(scope.create_permission()))?;
        let principal = &actor.principal;
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(Error::Validation(
                "Enter a key name between 1 and 64 characters",
            ));
        }
        let days = input.expires_in_days.unwrap_or(90);
        if !(1..=365).contains(&days) {
            return Err(Error::Validation("Choose an expiry between 1 and 365 days"));
        }
        validation::existing_password(&input.current_password)?;
        let verified = self
            .profile
            .verify_password(principal, input.current_password)
            .await
            .map_err(|error| match error {
                Error::InvalidCredentials => Error::Validation("Incorrect password"),
                other => other,
            })?;
        let mut tx = self.pool.begin().await?;
        roles::access::lock(&mut tx).await?;
        let user = users::lock(&mut tx, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&user)?;
        if user.password_hash != verified {
            return Err(Error::Unauthorized);
        }
        let actor = self.access.actor_in(&mut tx, principal).await?;
        scope.check(&actor, Some(scope.create_permission()))?;
        validate_scopes(
            scope,
            &actor,
            &input.permissions,
            &input.instance_permissions,
        )?;

        let token = match scope {
            Scope::Personal => Token::api_key()?,
            Scope::Panel => Token::panel_api_key()?,
        };
        let new_key = NewKey {
            id: self.ids.next()?,
            user: user.id,
            name,
            prefix: &token.raw[..12],
            hash: &token.hash,
            permissions: input.permissions.to_string(),
            instance_permissions: input.instance_permissions.to_string(),
            days,
        };
        let key = match scope {
            Scope::Personal => api_keys::create(&mut tx, new_key).await?,
            Scope::Panel => panel_api_keys::create(&mut tx, new_key).await?,
        }
        .ok_or(Error::Validation(
            "Key limit reached. Revoke an existing key first.",
        ))?;
        audit::record(
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: Some(user.id),
                target_user_id: (scope == Scope::Personal).then_some(user.id),
                role_id: None,
                action: match scope {
                    Scope::Panel => "panel_api_key.created",
                    Scope::Personal => "api_key.created",
                },
                metadata: json!({
                    "key_id": key.id,
                    "permissions": input.permissions,
                    "instance_permissions": input.instance_permissions,
                    "expires_in_days": days,
                }),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(Issued {
            key,
            token: token.raw,
        })
    }

    pub async fn revoke(&self, principal: &Principal, scope: Scope, id: i64) -> Result<(), Error> {
        let mut tx = self.pool.begin().await?;
        roles::access::lock(&mut tx).await?;
        let actor = self.access.actor_in(&mut tx, principal).await?;
        scope.check(
            &actor,
            (scope == Scope::Panel).then_some(Permission::PanelApiKeysRevoke),
        )?;
        let user_id = principal.session()?.user_id;
        let revoked = match scope {
            Scope::Personal => api_keys::revoke(&mut tx, user_id, id).await?,
            Scope::Panel => panel_api_keys::revoke(&mut tx, id).await?,
        };
        if !revoked {
            return Err(access::Error::NotFound("API key not found").into());
        }
        audit::record(
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: Some(user_id),
                target_user_id: (scope == Scope::Personal).then_some(user_id),
                role_id: None,
                action: match scope {
                    Scope::Panel => "panel_api_key.revoked",
                    Scope::Personal => "api_key.revoked",
                },
                metadata: json!({"key_id": id.to_string()}),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

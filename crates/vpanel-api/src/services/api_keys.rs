use super::{access::AccessService, ids::IdService, profile::ProfileService};
use crate::{
    db::{
        api_keys::{self, ApiKey, NewKey},
        audit, panel_api_keys, roles, users,
    },
    permissions::{Bitfield, Permission, catalog, workspaces},
    security::tokens::Token,
    services::{
        access::{self, Actor},
        auth::{AuthError, validation},
        sessions::Principal,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ApiKeyScope {
    Personal,
    Panel,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateApiKeyInput {
    name: String,
    current_password: String,
    expires_in_days: Option<i32>,
    #[serde(default)]
    permissions: Bitfield,
    #[serde(default)]
    instance_permissions: Bitfield,
}

#[derive(Serialize)]
pub struct ApiKeyList {
    keys: Vec<ApiKey>,
    catalog: Vec<catalog::PermissionResponse>,
}

#[derive(Serialize)]
pub struct IssuedApiKey {
    key: ApiKey,
    token: String,
}

pub struct ApiKeyService {
    pool: PgPool,
    ids: IdService,
    access: AccessService,
    profile: ProfileService,
}

impl ApiKeyScope {
    fn check(self, actor: &Actor, action: Option<Permission>) -> Result<(), AuthError> {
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

    pub async fn list_api_keys(
        &self,
        actor: &Actor,
        scope: ApiKeyScope,
    ) -> Result<ApiKeyList, AuthError> {
        scope.check(actor, None)?;
        let keys = match scope {
            ApiKeyScope::Personal => {
                api_keys::list_api_keys(&self.pool, actor.principal.session()?.user_id).await?
            }
            ApiKeyScope::Panel => panel_api_keys::list_panel_api_keys(&self.pool).await?,
        };
        // Keep old grants readable for revocation after a role change without
        // exposing the whole permission catalog through the account page.
        let mut visible = Bitfield::default();
        if actor.access.effective.contains(scope.create_permission()) {
            visible.include(&actor.access.effective);
            if scope == ApiKeyScope::Personal {
                visible.include(&actor.access.effective_instances);
            }
        }
        for key in &keys {
            for value in [&key.permissions, &key.instance_permissions] {
                visible.include(
                    &value
                        .parse()
                        .map_err(access::AccessError::StoredPermissions)?,
                );
            }
        }
        let catalog = supported(scope)
            .filter(|item| visible.contains(item.permission))
            .map(catalog::Definition::to_response)
            .collect();
        Ok(ApiKeyList { keys, catalog })
    }

    pub async fn create_api_key(
        &self,
        actor: &Actor,
        scope: ApiKeyScope,
        input: CreateApiKeyInput,
    ) -> Result<IssuedApiKey, AuthError> {
        scope.check(actor, Some(scope.create_permission()))?;
        let principal = &actor.principal;
        let name = input.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(AuthError::Validation(
                "Enter a key name between 1 and 64 characters",
            ));
        }
        let days = input.expires_in_days.unwrap_or(90);
        if !(1..=365).contains(&days) {
            return Err(AuthError::Validation(
                "Choose an expiry between 1 and 365 days",
            ));
        }
        validation::existing_password(&input.current_password)?;
        let verified = self
            .profile
            .verify_password(principal, input.current_password)
            .await
            .map_err(|error| match error {
                AuthError::InvalidCredentials => AuthError::Validation("Incorrect password"),
                other => other,
            })?;
        let mut tx = self.pool.begin().await?;
        roles::access::lock_access(&mut tx).await?;
        let user = users::lock_user(&mut tx, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        user.ensure_account_available()?;
        if user.password_hash != verified {
            return Err(AuthError::Unauthorized);
        }
        let actor = self.access.reload_actor(&mut tx, principal).await?;
        scope.check(&actor, Some(scope.create_permission()))?;
        validate_scopes(
            scope,
            &actor,
            &input.permissions,
            &input.instance_permissions,
        )?;

        let token = match scope {
            ApiKeyScope::Personal => Token::api_key()?,
            ApiKeyScope::Panel => Token::panel_api_key()?,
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
            ApiKeyScope::Personal => api_keys::create_api_key(&mut tx, new_key).await?,
            ApiKeyScope::Panel => panel_api_keys::create_panel_api_key(&mut tx, new_key).await?,
        }
        .ok_or(AuthError::Validation(
            "Key limit reached. Revoke an existing key first.",
        ))?;
        crate::services::audit::AuditService::record_audit_event(
            &self.ids,
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: Some(user.id),
                target_user_id: (scope == ApiKeyScope::Personal).then_some(user.id),
                role_id: None,
                action: match scope {
                    ApiKeyScope::Panel => "panel_api_key.created",
                    ApiKeyScope::Personal => "api_key.created",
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
        Ok(IssuedApiKey {
            key,
            token: token.raw,
        })
    }

    pub async fn revoke_api_key(
        &self,
        principal: &Principal,
        scope: ApiKeyScope,
        id: i64,
    ) -> Result<(), AuthError> {
        let mut tx = self.pool.begin().await?;
        roles::access::lock_access(&mut tx).await?;
        let actor = self.access.reload_actor(&mut tx, principal).await?;
        scope.check(
            &actor,
            (scope == ApiKeyScope::Panel).then_some(Permission::PanelApiKeysRevoke),
        )?;
        let user_id = principal.session()?.user_id;
        let revoked = match scope {
            ApiKeyScope::Personal => api_keys::revoke_api_key(&mut tx, user_id, id).await?,
            ApiKeyScope::Panel => panel_api_keys::revoke_panel_api_key(&mut tx, id).await?,
        };
        if !revoked {
            return Err(access::AccessError::NotFound("API key not found").into());
        }
        crate::services::audit::AuditService::record_audit_event(
            &self.ids,
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: Some(user_id),
                target_user_id: (scope == ApiKeyScope::Personal).then_some(user_id),
                role_id: None,
                action: match scope {
                    ApiKeyScope::Panel => "panel_api_key.revoked",
                    ApiKeyScope::Personal => "api_key.revoked",
                },
                metadata: json!({"key_id": id.to_string()}),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

pub(super) fn valid_panel_mask(mask: &Bitfield) -> bool {
    mask.contains(Permission::AdminAccess) && allowed_mask(ApiKeyScope::Panel).contains_all(mask)
}

// Only expose permissions for the routes available to keys. In particular
// never delegate Administrator, key creation, role or account management.
fn supported(scope: ApiKeyScope) -> impl Iterator<Item = &'static catalog::Definition> {
    catalog::ALL.iter().filter(move |d| {
        d.available
            && !(scope == ApiKeyScope::Panel && matches!(d.permission, Permission::ProfileView))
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

fn allowed_mask(scope: ApiKeyScope) -> Bitfield {
    let mut allowed = Bitfield::default();
    for def in supported(scope) {
        allowed.include(&Bitfield::flag(def.permission));
    }
    allowed
}

fn validate_scopes(
    scope: ApiKeyScope,
    actor: &Actor,
    panel: &Bitfield,
    guest: &Bitfield,
) -> Result<(), AuthError> {
    let empty = Bitfield::default();
    if guest == &empty && (panel == &empty || panel == &Bitfield::flag(Permission::AdminAccess)) {
        return Err(AuthError::Validation(
            "Choose at least one action for the key",
        ));
    }
    if scope == ApiKeyScope::Panel && (guest != &empty || !panel.contains(Permission::AdminAccess))
    {
        return Err(AuthError::Validation(
            "Panel keys require admin access and only support panel-wide permissions",
        ));
    }
    let allowed = allowed_mask(scope);
    if !allowed.contains_all(panel) || !allowed.contains_all(guest) {
        return Err(AuthError::Validation("Unsupported API key permission"));
    }
    let mut personal = Bitfield::flag(Permission::ProfileView);
    personal.include(&Bitfield::flag(Permission::PermissionsViewCatalog));
    if !personal.contains_all(panel) && !panel.contains(Permission::AdminAccess) {
        return Err(AuthError::Validation(
            "Include admin access for panel-wide permissions",
        ));
    }
    actor.ensure_grantable(panel)?;
    if scope == ApiKeyScope::Panel && panel.contains(Permission::UsersCreate) {
        actor.ensure_can_create_user()?;
    }
    actor.ensure_instance_grantable(guest)?;
    workspaces::validate(guest)?;
    Ok(())
}

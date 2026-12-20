pub mod access;
mod accounts;
pub mod api_keys;
pub mod auth;
pub mod blueprints;
pub mod context;
pub mod encryption;
pub mod error;
pub mod extensions;
pub mod health;
pub mod ids;
pub mod panel_config;
pub mod panel_settings;
pub mod profile;
pub mod rate_limits;
pub mod roles;
pub mod sessions;
pub mod themes;
pub mod users;
pub mod vnode_locations;
pub mod vnodes;
pub mod workspaces;

use self::{
    access::AccessService, auth::AuthService, context::ServiceContext,
    encryption::EncryptionService, health::HealthService, ids::IdService, profile::ProfileService,
    rate_limits::RateLimitService, roles::RoleService, sessions::SessionService,
    vnode_locations::LocationService, vnodes::VNodeService,
};
use crate::{integrations::mail::MailService, security::passwords::PasswordService};
use sqlx::PgPool;

pub struct Services {
    pub api_keys: api_keys::ApiKeyService,
    pub extensions: extensions::ExtensionService,
    pub blueprints: blueprints::BlueprintService,
    pub panel_config: panel_config::PanelConfigService,
    pub panel_settings: panel_settings::SettingsService,
    pub themes: themes::ThemeService,
    pub workspaces: workspaces::WorkspaceService,
    pub users: users::UserService,
    pub encryption: EncryptionService,
    pub vnode_locations: LocationService,
    pub vnodes: VNodeService,
    pub access: AccessService,
    pub roles: RoleService,
    pub auth: AuthService,
    pub health: HealthService,
    pub profile: ProfileService,
    pub sessions: SessionService,
    pub limits: RateLimitService,
}

impl Services {
    pub fn new(
        pool: PgPool,
        ids: IdService,
        passwords: PasswordService,
        mail: MailService,
        access: AccessService,
        roles: RoleService,
        encryption: EncryptionService,
    ) -> Self {
        let limits = RateLimitService::new(pool.clone());
        let context = ServiceContext::new(pool.clone(), ids.clone(), access.clone());

        let auth = AuthService::new(
            pool.clone(),
            ids.clone(),
            passwords.clone(),
            mail,
            limits.clone(),
        );

        let profile = ProfileService::new(pool.clone(), passwords, limits.clone());

        Self {
            api_keys: api_keys::ApiKeyService::new(
                pool.clone(),
                ids.clone(),
                access.clone(),
                profile.clone(),
            ),
            extensions: extensions::ExtensionService::new(context.clone()),
            blueprints: blueprints::BlueprintService::new(context.clone()),
            panel_config: panel_config::PanelConfigService::new(context.clone()),
            panel_settings: panel_settings::SettingsService::new(
                context.clone(),
                encryption.clone(),
            ),
            themes: themes::ThemeService::new(context.clone()),
            users: users::UserService::new(pool.clone(), ids, access.clone(), auth.clone()),
            vnode_locations: LocationService::new(context.clone()),
            workspaces: workspaces::WorkspaceService::new(context.clone()),
            vnodes: VNodeService::new(context, encryption.clone()),
            encryption,
            access,
            roles,
            auth,
            health: HealthService::new(pool.clone()),
            profile,
            sessions: SessionService::new(pool),
            limits,
        }
    }
}

pub mod access;
mod accounts;
pub mod auth;
pub mod blueprints;
pub mod encryption;
pub mod error;
pub mod health;
pub mod ids;
pub mod inventory;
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
    access::AccessService, auth::AuthService, encryption::EncryptionService, health::HealthService,
    ids::IdService, inventory::InventoryService, profile::ProfileService,
    rate_limits::RateLimitService, roles::RoleService, sessions::SessionService,
    vnode_locations::LocationService, vnodes::VNodeService,
};
use crate::{integrations::mail::MailService, security::passwords::PasswordService};
use sqlx::PgPool;

pub struct Services {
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
        let inventory = InventoryService::new(pool.clone(), ids.clone(), access.clone());

        let auth = AuthService::new(
            pool.clone(),
            ids.clone(),
            passwords.clone(),
            mail,
            limits.clone(),
        );

        Self {
            blueprints: blueprints::BlueprintService::new(inventory.clone()),
            panel_config: panel_config::PanelConfigService::new(inventory.clone()),
            panel_settings: panel_settings::SettingsService::new(
                inventory.clone(),
                encryption.clone(),
            ),
            themes: themes::ThemeService::new(inventory.clone()),
            users: users::UserService::new(pool.clone(), ids, access.clone(), auth.clone()),
            vnode_locations: LocationService::new(inventory.clone()),
            workspaces: workspaces::WorkspaceService::new(inventory.clone()),
            vnodes: VNodeService::new(inventory, encryption.clone()),
            encryption,
            access,
            roles,
            auth,
            health: HealthService::new(pool.clone()),
            profile: ProfileService::new(pool.clone(), passwords, limits.clone()),
            sessions: SessionService::new(pool),
            limits,
        }
    }
}

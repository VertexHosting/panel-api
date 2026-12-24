pub mod access;
pub mod api_keys;
pub mod audit;
pub mod auth;
pub mod blueprints;
pub mod context;
pub mod encryption;
pub mod extensions;
pub mod health;
pub mod ids;
pub mod instances;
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
pub mod webhooks;
pub mod workspaces;

use self::{
    access::AccessService, api_keys::ApiKeyService, audit::AuditService, auth::AuthService,
    blueprints::BlueprintService, context::ServiceContext, encryption::EncryptionService,
    extensions::ExtensionService, health::HealthService, ids::IdService,
    instances::InstanceService, panel_config::PanelConfigService,
    panel_settings::PanelSettingsService, profile::ProfileService, rate_limits::RateLimitService,
    roles::RoleService, sessions::SessionService, themes::ThemeService, users::UserService,
    vnode_locations::VNodeLocationService, vnodes::VNodeService, webhooks::WebhookService,
    workspaces::WorkspaceService,
};
use crate::{integrations::mail::MailService, security::passwords::PasswordService};
use sqlx::PgPool;

pub struct Services {
    pub access: AccessService,
    pub api_keys: ApiKeyService,
    pub audit: AuditService,
    pub auth: AuthService,
    pub blueprints: BlueprintService,
    pub encryption: EncryptionService,
    pub extensions: ExtensionService,
    pub health: HealthService,
    pub instances: InstanceService,
    pub panel_config: PanelConfigService,
    pub panel_settings: PanelSettingsService,
    pub profile: ProfileService,
    pub rate_limits: RateLimitService,
    pub roles: RoleService,
    pub sessions: SessionService,
    pub themes: ThemeService,
    pub users: UserService,
    pub vnode_locations: VNodeLocationService,
    pub vnodes: VNodeService,
    pub webhooks: WebhookService,
    pub workspaces: WorkspaceService,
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
        let rate_limits = RateLimitService::new(pool.clone());
        let context = ServiceContext::new(pool.clone(), ids.clone(), access.clone());

        let publisher = crate::webhooks::WebhookPublisher::new(ids.clone());
        let auth = AuthService::new(
            pool.clone(),
            ids.clone(),
            passwords.clone(),
            mail,
            rate_limits.clone(),
            publisher.clone(),
        );

        let profile = ProfileService::new(
            pool.clone(),
            passwords,
            rate_limits.clone(),
            publisher.clone(),
        );

        let vnodes = VNodeService::new(context.clone(), encryption.clone());

        Self {
            api_keys: ApiKeyService::new(
                pool.clone(),
                ids.clone(),
                access.clone(),
                profile.clone(),
            ),
            extensions: ExtensionService::new(context.clone()),
            blueprints: BlueprintService::new(context.clone()),
            panel_config: PanelConfigService::new(context.clone()),
            panel_settings: PanelSettingsService::new(context.clone(), encryption.clone()),
            themes: ThemeService::new(context.clone()),
            users: UserService::new(
                pool.clone(),
                ids,
                access.clone(),
                auth.clone(),
                publisher.clone(),
            ),
            vnode_locations: VNodeLocationService::new(context.clone()),
            webhooks: WebhookService::new(context.clone(), encryption.clone()),
            workspaces: WorkspaceService::new(context.clone()),
            instances: InstanceService::new(context, vnodes.clone(), publisher.clone()),
            vnodes,
            encryption,
            access,
            roles,
            auth,
            audit: AuditService::new(pool.clone()),
            health: HealthService::new(pool.clone()),
            profile,
            sessions: SessionService::new(pool, publisher),
            rate_limits,
        }
    }
}

use super::Bitfield;
use serde::Serialize;

// Bit numbers are part of the public API. Append new flags; never reuse old bits.
macro_rules! catalog {
    ($( $variant:ident = $bit:literal => ($name:literal, $description:literal, $default:literal, $available:literal) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        #[repr(u16)]
        pub enum Permission {
            $( $variant = $bit, )+
        }

        pub const ALL: &[Definition] = &[
            $( Definition {
                permission: Permission::$variant,
                name: $name,
                description: $description,
                default: $default,
                available: $available,
            }, )+
        ];
    };
}

catalog! {
    Administrator = 0 => ("administrator", "All permissions; role hierarchy still applies", false, true),
    ProfileView = 1 => ("profile.view", "View your own profile", true, true),
    ProfileUpdateName = 2 => ("profile.update_name", "Change your display name", true, true),
    ProfileUpdateUsername = 3 => ("profile.update_username", "Change your username", true, true),
    ProfileChangeEmail = 4 => ("profile.change_email", "Request an email change", true, true),
    ProfileChangePassword = 5 => ("profile.change_password", "Change your password", true, true),
    ProfileDelete = 6 => ("profile.delete", "Delete your account, except protected owners", true, true),
    SessionsViewOwn = 7 => ("sessions.view_own", "View your active sessions", true, true),
    SessionsRevokeOwn = 8 => ("sessions.revoke_own", "Revoke one of your sessions", true, true),
    SessionsRevokeAllOwn = 9 => ("sessions.revoke_all_own", "Revoke all your sessions", true, true),
    PermissionsViewCatalog = 10 => ("permissions.view_catalog", "View the permission catalog", true, true),

    RolesView = 16 => ("roles.view", "View platform roles", false, true),
    RolesCreate = 17 => ("roles.create", "Create roles below your highest role", false, true),
    RolesUpdate = 18 => ("roles.update", "Edit metadata of lower roles", false, true),
    RolesUpdatePermissions = 19 => ("roles.update_permissions", "Edit grants of lower roles", false, true),
    RolesDelete = 20 => ("roles.delete", "Delete lower custom roles", false, true),
    RolesReorder = 21 => ("roles.reorder", "Move lower custom roles", false, true),
    RolesAssign = 22 => ("roles.assign", "Assign lower roles to lower members", false, true),
    RolesRevoke = 23 => ("roles.revoke", "Remove lower roles from lower members", false, true),
    RolesViewMembers = 24 => ("roles.view_members", "List members assigned to a role", false, true),

    MembersViewRoles = 32 => ("members.view_roles", "View another member's roles", false, true),
    MembersViewPermissions = 33 => ("members.view_permissions", "View another member's effective permissions", false, true),

    UsersView = 40 => ("users.view", "List panel accounts", false, true),
    UsersUpdateProfile = 41 => ("users.update_profile", "Edit lower accounts", false, true),
    UsersDisable = 42 => ("users.disable", "Disable lower accounts", false, true),
    UsersEnable = 43 => ("users.enable", "Enable lower accounts", false, true),
    UsersDelete = 44 => ("users.delete", "Delete lower accounts", false, true),
    SessionsViewAny = 45 => ("sessions.view_any", "View lower members' sessions", false, true),
    SessionsRevokeAny = 46 => ("sessions.revoke_any", "Revoke lower members' sessions", false, true),
    UsersCreate = 47 => ("users.create", "Create accounts and send setup links", false, true),

    UsersSendReset = 48 => ("users.send_reset", "Send password reset or verification links to lower accounts", false, true),
    UsersChangeEmail = 49 => ("users.change_email", "Change lower accounts' email addresses and require verification", false, true),

    LocationsView = 64 => ("locations.view", "View vNode locations", false, true),
    LocationsCreate = 65 => ("locations.create", "Create vNode locations", false, true),
    LocationsUpdate = 66 => ("locations.update", "Edit vNode locations", false, true),
    LocationsDelete = 67 => ("locations.delete", "Delete unused vNode locations", false, true),

    VNodesView = 80 => ("vnodes.view", "View vNode metadata without credentials", false, true),
    VNodesCreate = 81 => ("vnodes.create", "Register vNodes", false, true),
    VNodesUpdate = 82 => ("vnodes.update", "Edit vNode metadata and location", false, true),
    VNodesDelete = 83 => ("vnodes.delete", "Remove vNode registrations", false, true),
    VNodesUpdateEndpoint = 84 => ("vnodes.update_endpoint", "Change vNode API endpoints", false, true),
    VNodesRotateCredentials = 85 => ("vnodes.rotate_credentials", "Replace encrypted vNode credentials", false, true),
    VNodesSetMaintenance = 86 => ("vnodes.set_maintenance", "Change vNode maintenance mode", false, true),
    VNodesHealth = 87 => ("vnodes.health", "Check vNode reachability and API health", false, true),
    VNodesReport = 88 => ("vnodes.report", "Read vNode host statistics, capacity and history", false, true),
    VNodesGuestStats = 89 => ("vnodes.guest_stats", "Read per-instance resource statistics", false, true),
    VNodesNetworking = 90 => ("vnodes.networking", "Inspect vNode networks and address and port capacity", false, true),
    VNodesCreateNetwork = 91 => ("vnodes.create_network", "Create managed vNode bridges", false, true),
    VNodesCreateIpPool = 92 => ("vnodes.create_ip_pool", "Create vNode address pools", false, true),
    VNodesCreatePortPool = 93 => ("vnodes.create_port_pool", "Create vNode TCP and UDP port pools", false, true),
    VNodesReconcileNetworking = 94 => ("vnodes.reconcile_networking", "Reconcile vNode network configuration", false, true),

    AuditLogView = 96 => ("audit_log.view", "View access-control audit events", false, true),
    VNodesUpdateNetwork = 97 => ("vnodes.update_network", "Edit vNode bridge settings", false, true),
    VNodesDeleteNetwork = 98 => ("vnodes.delete_network", "Delete managed vNode bridges", false, true),
    VNodesUpdateIpPool = 99 => ("vnodes.update_ip_pool", "Edit vNode address pools", false, true),
    VNodesDeleteIpPool = 100 => ("vnodes.delete_ip_pool", "Delete vNode address pools", false, true),
    VNodesUpdatePortPool = 101 => ("vnodes.update_port_pool", "Edit vNode port pools", false, true),
    VNodesDeletePortPool = 102 => ("vnodes.delete_port_pool", "Delete vNode port pools", false, true),
    VNodesManageAllocationAliases = 103 => ("vnodes.manage_allocation_aliases", "Change the public addresses customers see for vNode allocations", false, true),

    InstancesView = 112 => ("instances.view", "View instance inventory and creation status", false, true),
    InstancesCreate = 113 => ("instances.create", "Create containers and virtual machines", false, true),
    InstancesImport = 114 => ("instances.import", "Register existing vNode instances", false, true),
    InstancesAssign = 115 => ("instances.assign", "Grant or revoke customer access to a guest, including its data", false, true),
    InstancesDelete = 116 => ("instances.delete", "Permanently delete instances", false, true),
    InstancesStart = 117 => ("instances.start", "Start instances", false, true),
    InstancesStop = 118 => ("instances.stop", "Stop instances", false, true),
    InstancesResources = 119 => ("instances.resources", "Change CPU, memory and disk limits", false, true),
    InstancesDetails = 120 => ("instances.details", "Inspect full Incus configuration, including sensitive values", false, true),
    InstancesProvisioning = 121 => ("instances.provisioning", "View installer status and output", false, true),
    InstancesReinstall = 122 => ("instances.reinstall", "Run blueprint instructions as guest root", false, true),
    InstancesExec = 123 => ("instances.exec", "Execute commands as guest root", false, true),
    InstancesTerminal = 124 => ("instances.terminal", "Open interactive guest root shells", false, true),
    InstancesLogs = 125 => ("instances.logs", "Follow guest log files", false, true),
    InstancesAgentView = 126 => ("instances.agent_view", "View vNode Agent health", false, true),
    InstancesAgentManage = 127 => ("instances.agent_manage", "Install, update, repair and remove vNode Agent", false, true),

    InstancesAppsView = 128 => ("instances.apps_view", "Read application configuration including environment variables", false, true),
    InstancesAppsManage = 129 => ("instances.apps_manage", "Choose the primary application and manage applications with guest root access", false, true),
    InstancesAppsPower = 130 => ("instances.apps_power", "Control managed application processes", false, true),
    InstancesAppsConsole = 131 => ("instances.apps_console", "Read application output and send input", false, true),
    InstancesFilesRead = 132 => ("instances.files_read", "Browse, read and download guest files", false, true),
    InstancesFilesWrite = 133 => ("instances.files_write", "Modify guest files as root, including uploads and archives", false, true),
    InstancesNetworking = 134 => ("instances.networking", "Inspect instance network allocations", false, true),
    InstancesInterfaces = 135 => ("instances.interfaces", "Attach and detach network interfaces", false, true),
    InstancesPorts = 136 => ("instances.ports", "Assign, rename and release forwarded ports", false, true),
    InstancesStats = 137 => ("instances.stats", "View live instance usage", false, true),
    InstancesForget = 138 => ("instances.forget", "Remove stale registrations without deleting the guest", false, true),
    InstancesRename = 139 => ("instances.rename", "Rename instances in vPanel", false, true),
    InstancesMenusUse = 140 => ("instances.menus_use", "View and use instance menu controls", false, true),
    InstancesMenusManage = 141 => ("instances.menus_manage", "Manage instance menus. Script access also requires guest exec.", false, true),
    InstancesAppMenusUse = 142 => ("instances.app_menus_use", "View and use application menu controls", false, true),
    InstancesAppMenusManage = 143 => ("instances.app_menus_manage", "Manage application menus. Script access also requires guest exec.", false, true),

    WorkspacesCreate = 144 => ("workspaces.create", "Create shared workspaces", true, true),
    WorkspacesJoin = 145 => ("workspaces.join", "Accept workspace invitations", true, true),
    AdminAccess = 146 => ("admin.access", "Access the admin panel and administrative API routes. Each action still requires its own permission.", false, true),

    PanelConfigView = 152 => ("panel_config.view", "View panel settings and configuration presets", false, true),
    PanelConfigCreate = 153 => ("panel_config.create", "Create inactive presets", false, true),
    PanelConfigUpdate = 154 => ("panel_config.update", "Edit configuration presets", false, true),
    PanelConfigActivate = 155 => ("panel_config.activate", "Activate a preset or publish changes to the active preset", false, true),
    PanelConfigDelete = 156 => ("panel_config.delete", "Delete inactive presets", false, true),
    PanelConfigEmail = 157 => ("panel_config.email", "Change the outgoing email address and sender name", false, true),
    PanelConfigResendKey = 158 => ("panel_config.resend_key", "Replace the Resend API key", false, true),
    PanelConfigFrontendUrl = 159 => ("panel_config.frontend_url", "Change the trusted browser origin and destination for account links", false, true),

    BlueprintsView = 160 => ("blueprints.view", "Browse stored packages and inspect their manifests", false, true),
    BlueprintsUpload = 161 => ("blueprints.upload", "Add packages to the shared blueprint library", false, true),
    BlueprintsDownload = 162 => ("blueprints.download", "Download original blueprint packages", false, true),
    BlueprintsUse = 163 => ("blueprints.use", "Use stored packages when creating or reinstalling instances", false, true),
    BlueprintsDelete = 164 => ("blueprints.delete", "Delete stored blueprint packages", false, true),
    BlueprintsUpdate = 165 => ("blueprints.update", "Replace a stored package used for future deployments", false, true),

    ThemesView = 168 => ("themes.view", "Browse themes and preview unpublished CSS and assets", false, true),
    ThemesImport = 169 => ("themes.import", "Import trusted theme packages", false, true),
    ThemesExport = 170 => ("themes.export", "Download original theme packages", false, true),
    ThemesApply = 171 => ("themes.apply", "Assign themes to presets and publish them in Preferences", false, true),
    ThemesDelete = 172 => ("themes.delete", "Delete themes that no preset uses", false, true),
    ThemesUpdate = 173 => ("themes.update", "Replace unpublished themes that no preset uses", false, true),
    PanelConfigSmtp = 174 => ("panel_config.smtp", "Configure, check or remove the SMTP server used for account emails", false, true),
    PanelConfigMailProvider = 175 => ("panel_config.mail_provider", "Switch email providers or turn off account email delivery", false, true),

    InstancesSuspend = 176 => ("instances.suspend", "Suspend customer access and stop instances", false, true),
    InstancesUnsuspend = 177 => ("instances.unsuspend", "Restore customer access without starting instances", false, true),
    InstancesForceStop = 178 => ("instances.force_stop", "Cut power to unresponsive instances. Unsaved data can be lost and ephemeral instances are deleted.", false, true),
    InstancesBackupsView = 179 => ("instances.backups_view", "See backup slots, file selections and status", false, true),
    InstancesBackupsCreate = 180 => ("instances.backups_create", "Fill empty slots. Requires backup and file visibility.", false, true),
    InstancesBackupsDownload = 181 => ("instances.backups_download", "Download archives including historical files. Requires backup and file visibility.", false, true),
    InstancesBackupsRestore = 182 => ("instances.backups_restore", "Restore into a new folder. Requires backup visibility and file read and write access.", false, true),
    InstancesBackupsDelete = 183 => ("instances.backups_delete", "Permanently remove backups. Requires backup visibility.", false, true),
    InstancesBackupSlots = 184 => ("instances.backup_slots", "Configure backup slots, storage engines and size limits. Requires backup visibility.", false, true),
    ApiKeysCreate = 185 => ("api_keys.create", "Create and use personal API keys with selected permissions", false, true),
    PanelApiKeysView = 186 => ("panel_api_keys.view", "List panel API keys and their grants without seeing secrets", false, true),
    PanelApiKeysCreate = 187 => ("panel_api_keys.create", "Issue independent panel keys with permissions you hold. Grants persist after you lose access.", false, true),
    PanelApiKeysRevoke = 188 => ("panel_api_keys.revoke", "Revoke any panel API key and disconnect its integration", false, true),
    ExtensionsView = 189 => ("extensions.view", "View installed extensions, their configuration and user grants", false, true),
    ExtensionsInstall = 190 => ("extensions.install", "Install, replace and download .vpx packages", false, true),
    ExtensionsManage = 191 => ("extensions.manage", "Enable extensions and set their audience and backend origin", false, true),
    ExtensionsSecrets = 192 => ("extensions.secrets", "Rotate backend secrets that redeem extension sign-in codes", false, true),
    ExtensionsDelete = 193 => ("extensions.delete", "Uninstall extensions and delete their configuration", false, true),
    ExtensionsHost = 194 => ("extensions.host", "Change the shared origin serving all installed extension pages", false, true),
    WebhooksView = 195 => ("webhooks.view", "View webhook origins, subscriptions, event data and delivery history", false, true),
    WebhooksManage = 196 => ("webhooks.manage", "Manage panel-wide event subscriptions and destinations, including full URLs", false, true),
    WebhooksSecrets = 197 => ("webhooks.secrets", "Rotate webhook signing secrets", false, true),
}

pub struct Definition {
    pub permission: Permission,
    pub name: &'static str,
    pub description: &'static str,
    pub default: bool,
    pub available: bool,
}

#[derive(Serialize)]
pub struct PermissionResponse {
    pub bit: u16,
    pub instance_scoped: bool,
    pub value: Bitfield,
    pub name: &'static str,
    pub description: &'static str,
    pub default: bool,
    pub available: bool,
}

impl Definition {
    pub fn to_response(&self) -> PermissionResponse {
        PermissionResponse {
            bit: self.permission as u16,
            instance_scoped: super::workspaces::supports(self.permission),
            value: Bitfield::flag(self.permission),
            name: self.name,
            description: self.description,
            default: self.default,
            available: self.available,
        }
    }
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventFilter {
    InstanceId,
    ApplicationId,
    #[serde(rename = "vnode_id")]
    VNodeId,
    UserId,
    WorkspaceId,
    RoleId,
    LocationId,
    BlueprintId,
    ThemeId,
    ExtensionId,
    PresetId,
    WebhookId,
    Path,
}

// The optional last string maps a panel audit action to its public event.
// Events without it are emitted directly, e.g. after a vNode confirms a change.
macro_rules! webhook_events {
    ($vis:vis $name:ident {
        $(
            $variant:ident => (
                $value:literal,
                [$( $filter:ident ),* $(,)?] $(, $audit:literal)?
            )
        ),+ $(,)?
    }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
        #[sqlx(type_name = "text")]
        $vis enum $name {
            $(
                #[serde(rename = $value)]
                #[sqlx(rename = $value)]
                $variant,
            )+
        }

        impl $name {
            $vis fn as_str(&self) -> &'static str {
                match self {
                    $( Self::$variant => $value, )+
                }
            }

            $vis fn from_slug(slug: &str) -> Option<Self> {
                match slug {
                    $( $value => Some(Self::$variant), )+
                    _ => None,
                }
            }

            $vis fn from_audit(action: &str) -> Option<Self> {
                match action {
                    $($( $audit => Some(Self::$variant), )?)+
                    _ => None,
                }
            }

            $vis fn allowed_filters(&self) -> &'static [EventFilter] {
                match self {
                    $(
                        Self::$variant => &[
                            $( EventFilter::$filter, )*
                        ],
                    )+
                }
            }

            $vis const ALL: &'static [$name] = &[$($name::$variant, )+];
        }
    }
}

webhook_events! {
    pub Event {
        InstanceCreated => ("instances.created", [VNodeId]),
        InstanceImported => ("instances.imported", [VNodeId]),
        InstanceSuspended => ("instances.suspended", [InstanceId, VNodeId]),
        InstanceUnsuspended => ("instances.unsuspended", [InstanceId, VNodeId]),
        InstanceDeleted => ("instances.deleted", [InstanceId, VNodeId]),
        InstanceUnregistered => ("instances.unregistered", [InstanceId, VNodeId]),
        InstanceStarted => ("instances.started", [InstanceId, VNodeId]),
        InstanceStopped => ("instances.stopped", [InstanceId, VNodeId]),
        InstanceForceStopped => ("instances.force_stopped", [InstanceId, VNodeId]),
        InstanceRestarted => ("instances.restarted", [InstanceId, VNodeId]),
        InstanceResized => ("instances.resized", [InstanceId, VNodeId]),
        InstanceReinstallAccepted => ("instances.reinstall_accepted", [InstanceId, VNodeId]),
        InstanceCommandExecuted => ("instances.command_executed", [InstanceId, VNodeId]),
        InstanceAgentInstalled => ("instances.agent_installed", [InstanceId, VNodeId]),
        InstanceAgentUpdated => ("instances.agent_updated", [InstanceId, VNodeId]),
        InstanceAgentRepaired => ("instances.agent_repaired", [InstanceId, VNodeId]),
        InstanceAgentRemoved => ("instances.agent_removed", [InstanceId, VNodeId]),
        InstanceInterfaceAttached => ("instances.interface_attached", [InstanceId, VNodeId]),
        InstanceInterfaceDetached => ("instances.interface_detached", [InstanceId, VNodeId]),
        InstancePortForwarded => ("instances.port_forwarded", [InstanceId, VNodeId]),
        InstancePortReleased => ("instances.port_released", [InstanceId, VNodeId]),

        InstanceFavorited => ("instances.favorited", [InstanceId, VNodeId, UserId]),
        InstanceUnfavorited => ("instances.unfavorited", [InstanceId, VNodeId, UserId]),

        InstanceRegistrationRequested => ("instances.registration_requested", [VNodeId], "instance.registration_requested"),

        InstanceAgentChangeRequested => ("instances.agent_change_requested", [InstanceId, VNodeId], "instance.agent_change_requested"),
        InstanceAppChangeRequested => ("instances.app_change_requested", [InstanceId, VNodeId], "instance.app_change_requested"),
        InstanceAppCreateRequested => ("instances.app_create_requested", [InstanceId, VNodeId], "instance.app_create_requested"),
        InstanceAppPowerRequested => ("instances.app_power_requested", [InstanceId, VNodeId], "instance.app_power_requested"),
        InstanceAttachRequested => ("instances.attach_requested", [InstanceId, VNodeId], "instance.attach_requested"),
        InstanceBackupDeleteRequested => ("instances.backup_delete_requested", [InstanceId, VNodeId], "instance.backup_delete_requested"),
        InstanceBackupDownloadRequested => ("instances.backup_download_requested", [InstanceId, VNodeId], "instance.backup_download_requested"),
        InstanceBackupRequested => ("instances.backup_requested", [InstanceId, VNodeId], "instance.backup_requested"),
        InstanceBackupRestoreRequested => ("instances.backup_restore_requested", [InstanceId, VNodeId], "instance.backup_restore_requested"),
        InstanceBackupSlotCreateRequested => ("instances.backup_slot_create_requested", [InstanceId, VNodeId], "instance.backup_slot_create_requested"),
        InstanceBackupSlotDeleteRequested => ("instances.backup_slot_delete_requested", [InstanceId, VNodeId], "instance.backup_slot_delete_requested"),
        InstanceBackupSlotUpdateRequested => ("instances.backup_slot_update_requested", [InstanceId, VNodeId], "instance.backup_slot_update_requested"),
        InstanceDeleteRequested => ("instances.delete_requested", [InstanceId, VNodeId], "instance.delete_requested"),
        InstanceDetachRequested => ("instances.detach_requested", [InstanceId, VNodeId], "instance.detach_requested"),
        InstanceExecRequested => ("instances.exec_requested", [InstanceId, VNodeId], "instance.exec_requested"),
        InstanceFileChangeRequested => ("instances.file_change_requested", [InstanceId, VNodeId], "instance.file_change_requested"),
        InstanceForceStopRequested => ("instances.force_stop_requested", [InstanceId, VNodeId], "instance.force_stop_requested"),
        InstanceForwardRequested => ("instances.forward_requested", [InstanceId, VNodeId], "instance.forward_requested"),
        InstanceReinstallRequested => ("instances.reinstall_requested", [InstanceId, VNodeId], "instance.reinstall_requested"),
        InstanceReleaseRequested => ("instances.release_requested", [InstanceId, VNodeId], "instance.release_requested"),
        InstanceResizeRequested => ("instances.resize_requested", [InstanceId, VNodeId], "instance.resize_requested"),
        InstanceStartRequested => ("instances.start_requested", [InstanceId, VNodeId], "instance.start_requested"),
        InstanceStopRequested => ("instances.stop_requested", [InstanceId, VNodeId], "instance.stop_requested"),
        InstanceUnregisterRequested => ("instances.unregister_requested", [InstanceId, VNodeId], "instance.unregister_requested"),

        InstanceRenamed => ("instances.renamed", [InstanceId, VNodeId], "instance.renamed"),
        InstanceAssignmentChanged => ("instances.assignment_changed", [InstanceId, VNodeId], "instance.assignment_changed"),
        InstanceAllocationRenamed => ("instances.allocation_renamed", [InstanceId, VNodeId], "instance.allocation_renamed"),
        InstanceMenusImported => ("instances.menus_imported", [InstanceId], "instance.menus_imported"),

        InstancePrimaryApplicationChanged => ("instances.primary_application_changed", [InstanceId, VNodeId, ApplicationId], "instance.primary_application_changed"),
        InstanceMenuActionExecuted => ("instances.menu_action_executed", [InstanceId, ApplicationId]),
        InstanceMenuActionRequested => ("instances.menu_action_requested", [InstanceId, ApplicationId], "instance.menu_action_requested"),
        InstanceMenuCreated => ("instances.menu_created", [InstanceId, ApplicationId], "instance.menu_created"),
        InstanceMenuDeleted => ("instances.menu_deleted", [InstanceId, ApplicationId], "instance.menu_deleted"),
        InstanceMenuItemCreated => ("instances.menu_item_created", [InstanceId, ApplicationId], "instance.menu_item_created"),
        InstanceMenuItemDeleted => ("instances.menu_item_deleted", [InstanceId, ApplicationId], "instance.menu_item_deleted"),
        InstanceMenuItemMoved => ("instances.menu_item_moved", [InstanceId, ApplicationId], "instance.menu_item_moved"),
        InstanceMenuItemUpdated => ("instances.menu_item_updated", [InstanceId, ApplicationId], "instance.menu_item_updated"),
        InstanceMenuMoved => ("instances.menu_moved", [InstanceId, ApplicationId], "instance.menu_moved"),
        InstanceMenuReadRequested => ("instances.menu_read_requested", [InstanceId, ApplicationId], "instance.menu_read_requested"),
        InstanceMenuScriptRead => ("instances.menu_script_read", [InstanceId, ApplicationId], "instance.menu_script_read"),
        InstanceMenuUpdated => ("instances.menu_updated", [InstanceId, ApplicationId], "instance.menu_updated"),

        InstanceTerminalRequested => ("instances.terminal_requested", [InstanceId, VNodeId], "instance.terminal_requested"),

        ApplicationCreated => ("applications.created", [InstanceId, VNodeId]),
        ApplicationUpdated => ("applications.updated", [InstanceId, VNodeId, ApplicationId]),
        ApplicationDeleted => ("applications.deleted", [InstanceId, VNodeId, ApplicationId]),
        ApplicationStarted => ("applications.started", [InstanceId, VNodeId, ApplicationId]),
        ApplicationStopped => ("applications.stopped", [InstanceId, VNodeId, ApplicationId]),
        ApplicationRestarted => ("applications.restarted", [InstanceId, VNodeId, ApplicationId]),
        ApplicationKilled => ("applications.killed", [InstanceId, VNodeId, ApplicationId]),

        FileUpdated => ("files.updated", [InstanceId, VNodeId, ApplicationId, Path]),
        FileUploaded => ("files.uploaded", [InstanceId, VNodeId, ApplicationId, Path]),
        FileCreated => ("files.created", [InstanceId, VNodeId, ApplicationId, Path]),
        FileFolderCreated => ("files.folder_created", [InstanceId, VNodeId, ApplicationId, Path]),
        FileDeleted => ("files.deleted", [InstanceId, VNodeId, ApplicationId, Path]),
        FileCopied => ("files.copied", [InstanceId, VNodeId, ApplicationId, Path]),
        FileMoved => ("files.moved", [InstanceId, VNodeId, ApplicationId, Path]),
        FileCompressed => ("files.compressed", [InstanceId, VNodeId, ApplicationId, Path]),
        FileExtracted => ("files.extracted", [InstanceId, VNodeId, ApplicationId, Path]),
        FilePermissionsChanged => ("files.permissions_changed", [InstanceId, VNodeId, ApplicationId, Path]),

        BackupCreationAccepted => ("backups.creation_accepted", [InstanceId, VNodeId]),
        BackupRestoreAccepted => ("backups.restore_accepted", [InstanceId, VNodeId]),
        BackupDeleted => ("backups.deleted", [InstanceId, VNodeId]),
        BackupDownloadStarted => ("backups.download_started", [InstanceId, VNodeId]),
        BackupSlotCreated => ("backups.slot_created", [InstanceId, VNodeId]),
        BackupSlotUpdated => ("backups.slot_updated", [InstanceId, VNodeId]),
        BackupSlotDeleted => ("backups.slot_deleted", [InstanceId, VNodeId]),

        VNodeCreated => ("vnodes.created", [LocationId], "vnode.created"),
        VNodeUpdated => ("vnodes.updated", [VNodeId, LocationId], "vnode.updated"),
        VNodeDeleted => ("vnodes.deleted", [VNodeId], "vnode.deleted"),
        VNodeEndpointChanged => ("vnodes.endpoint_changed", [VNodeId], "vnode.endpoint_changed"),
        VNodeMaintenanceChanged => ("vnodes.maintenance_changed", [VNodeId], "vnode.maintenance_changed"),
        VNodeAllocationAliasChanged => ("vnodes.allocation_alias_changed", [VNodeId], "vnode.allocation_alias_changed"),
        VNodeCredentialsRewrapped => ("vnodes.credentials_rewrapped", [VNodeId], "vnode.credentials_rewrapped"),
        VNodeCredentialsRotated => ("vnodes.credentials_rotated", [VNodeId], "vnode.credentials_rotated"),
        VNodeNetworkingCompleted => ("vnodes.networking_completed", [VNodeId], "vnode.networking_completed"),
        VNodeNetworkingRejected => ("vnodes.networking_rejected", [VNodeId], "vnode.networking_rejected"),
        VNodeNetworkingRequested => ("vnodes.networking_requested", [VNodeId], "vnode.networking_requested"),
        VNodeNetworkingUnconfirmed => ("vnodes.networking_unconfirmed", [VNodeId], "vnode.networking_unconfirmed"),

        LocationCreated => ("locations.created", [], "location.created"),
        LocationUpdated => ("locations.updated", [LocationId], "location.updated"),
        LocationDeleted => ("locations.deleted", [LocationId], "location.deleted"),

        WorkspaceCreated => ("workspaces.created", [], "workspace.created"),
        WorkspaceRenamed => ("workspaces.renamed", [WorkspaceId], "workspace.renamed"),
        WorkspaceDeleted => ("workspaces.deleted", [WorkspaceId], "workspace.deleted"),

        WorkspaceInvited => ("workspaces.invited", [WorkspaceId, UserId], "workspace.invited"),
        WorkspaceInvitationRevoked => ("workspaces.invitation_revoked", [WorkspaceId, UserId], "workspace.invitation_revoked"),
        WorkspaceJoined => ("workspaces.joined", [WorkspaceId, UserId], "workspace.joined"),
        WorkspaceDeclined => ("workspaces.declined", [WorkspaceId, UserId], "workspace.declined"),
        WorkspaceLeft => ("workspaces.left", [WorkspaceId, UserId], "workspace.left"),
        WorkspaceMemberRemoved => ("workspaces.member_removed", [WorkspaceId, UserId], "workspace.member_removed"),
        WorkspacePermissionsUpdated => ("workspaces.permissions_updated", [WorkspaceId, UserId], "workspace.permissions_updated"),

        WorkspaceOverrideUpdated => ("workspaces.override_updated", [WorkspaceId, InstanceId, UserId], "workspace.override_updated"),

        UserCreated => ("users.created", []),

        UserLoggedOut => ("users.logged_out", [UserId]),
        UserSetupRequested => ("users.setup_requested", [UserId]),
        UserLoggedIn => ("users.logged_in", [UserId]),
        UserLoginVerificationRequested => ("users.login_verification_requested", [UserId]),
        UserLoginIpVerified => ("users.login_ip_verified", [UserId]),
        UserVerificationRequested => ("users.verification_requested", [UserId]),
        UserEmailChangeRequested => ("users.email_change_requested", [UserId]),
        UserEmailVerified => ("users.email_verified", [UserId]),
        UserPasswordResetRequested => ("users.password_reset_requested", [UserId]),
        UserPasswordReset => ("users.password_reset", [UserId]),
        UserPasswordChanged => ("users.password_changed", [UserId]),
        UserSetupCompleted => ("users.setup_completed", [UserId]),

        UserDeleted => ("users.deleted", [UserId], "user.deleted"),
        UserDisabled => ("users.disabled", [UserId], "user.disabled"),
        UserEnabled => ("users.enabled", [UserId], "user.enabled"),
        UserEmailChanged => ("users.email_changed", [UserId], "user.email_changed"),
        UserLinkRequested => ("users.link_requested", [UserId], "user.link_requested"),
        UserProfileUpdated => ("users.profile_updated", [UserId], "user.profile_updated"),
        UserSessionRevoked => ("users.session_revoked", [UserId], "user.session_revoked"),
        UserSessionsRevoked => ("users.sessions_revoked", [UserId], "user.sessions_revoked"),

        RoleCreated => ("roles.created", [], "role.created"),
        RoleDeleted => ("roles.deleted", [RoleId], "role.deleted"),
        RoleMoved => ("roles.moved", [RoleId], "role.moved"),
        RoleUpdated => ("roles.updated", [RoleId], "role.updated"),

        RoleInitialized => ("roles.initialized", [], "roles.initialized"),

        MemberRoleAssigned => ("members.role_assigned", [RoleId, UserId], "member.role_assigned"),
        MemberRoleRevoked => ("members.role_revoked", [RoleId, UserId], "member.role_revoked"),

        OwnerGranted => ("owners.granted", [RoleId, UserId], "owner.granted"),
        OwnerTransferred => ("owners.transferred", [RoleId, UserId], "owner.transferred"),

        ApiKeyCreated => ("api_keys.created", [UserId], "api_key.created"),
        ApiKeyRevoked => ("api_keys.revoked", [UserId], "api_key.revoked"),

        PanelApiKeyCreated => ("panel_api_keys.created", [], "panel_api_key.created"),
        PanelApiKeyRevoked => ("panel_api_keys.revoked", [], "panel_api_key.revoked"),

        BlueprintUploaded => ("blueprints.uploaded", [], "blueprint.uploaded"),
        BlueprintReplaced => ("blueprints.replaced", [BlueprintId], "blueprint.replaced"),
        BlueprintDeleted => ("blueprints.deleted", [BlueprintId], "blueprint.deleted"),

        ExtensionConfigured => ("extensions.configured", [ExtensionId], "extension.configured"),
        ExtensionInstalled => ("extensions.installed", [], "extension.installed"),
        ExtensionReplaced => ("extensions.replaced", [ExtensionId], "extension.replaced"),
        ExtensionSecretRotated => ("extensions.secret_rotated", [ExtensionId], "extension.secret_rotated"),
        ExtensionDeleted => ("extensions.deleted", [ExtensionId], "extension.deleted"),

        ThemeImported => ("themes.imported", [], "theme.imported"),
        ThemeReplaced => ("themes.replaced", [ThemeId], "theme.replaced"),
        ThemeDeleted => ("themes.deleted", [ThemeId], "theme.deleted"),

        PanelConfigActivated => ("panel_config.activated", [PresetId], "panel_config.activated"),
        PanelConfigCreated => ("panel_config.created", [], "panel_config.created"),
        PanelConfigDeleted => ("panel_config.deleted", [PresetId], "panel_config.deleted"),
        PanelConfigUpdated => ("panel_config.updated", [PresetId], "panel_config.updated"),

        PanelSettingsSmtpRemoved => ("panel_settings.smtp_removed", [], "panel_settings.smtp_removed"),
        PanelSettingsUpdated => ("panel_settings.updated", [], "panel_settings.updated"),

        WebhookCreated => ("webhooks.created", [], "webhook.created"),
        WebhookUpdated => ("webhooks.updated", [WebhookId], "webhook.updated"),
        WebhookDeleted => ("webhooks.deleted", [WebhookId], "webhook.deleted"),
        WebhookSecretRotated => ("webhooks.secret_rotated", [WebhookId], "webhook.secret_rotated"),
        WebhookSubscriptionCreated => ("webhooks.subscription_created", [WebhookId], "webhook.subscription_created"),
        WebhookSubscriptionDeleted => ("webhooks.subscription_deleted", [WebhookId], "webhook.subscription_deleted"),
        WebhookSubscriptionUpdated => ("webhooks.subscription_updated", [WebhookId], "webhook.subscription_updated"),
    }
}

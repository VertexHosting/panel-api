// Workspace bitfields live on membership records and are never merged with
// platform roles. Reuse the guest action numbers so both surfaces agree.
use super::{
    Bitfield,
    Permission::{self, *},
};
use crate::services::access::AccessError;

pub const RENAME: u16 = 160;
pub const MEMBERS: u16 = 161;
pub const INVITE: u16 = 162;
pub const EDIT_GRANTS: u16 = 163;
pub const REMOVE: u16 = 164;
pub const OVERRIDES: u16 = 165;

const DEFAULT_GUEST: &[Permission] = &[
    InstancesView,
    InstancesRename,
    InstancesStart,
    InstancesStop,
    InstancesStats,
    InstancesNetworking,
    InstancesExec,
    InstancesTerminal,
    InstancesLogs,
    InstancesAgentView,
    InstancesAgentManage,
    InstancesAppsView,
    InstancesAppsManage,
    InstancesAppsPower,
    InstancesAppsConsole,
    InstancesMenusUse,
    InstancesMenusManage,
    InstancesAppMenusUse,
    InstancesAppMenusManage,
    InstancesFilesRead,
    InstancesFilesWrite,
];

// These actions require explicit grants even on an existing installation.
const OPT_IN: &[Permission] = &[
    InstancesProvisioning,
    InstancesReinstall,
    InstancesDelete,
    InstancesForceStop,
    InstancesBackupsView,
    InstancesBackupsCreate,
    InstancesBackupsDownload,
    InstancesBackupsRestore,
    InstancesBackupsDelete,
];

const DEPENDENCIES: &[(Permission, Permission)] = &[
    (InstancesFilesWrite, InstancesFilesRead),
    (InstancesBackupsCreate, InstancesBackupsView),
    (InstancesBackupsCreate, InstancesFilesRead),
    (InstancesBackupsDownload, InstancesBackupsView),
    (InstancesBackupsDownload, InstancesFilesRead),
    (InstancesBackupsRestore, InstancesBackupsView),
    (InstancesBackupsRestore, InstancesFilesWrite),
    (InstancesBackupsDelete, InstancesBackupsView),
    (InstancesAgentManage, InstancesAgentView),
    (InstancesAppsManage, InstancesAppsView),
    (InstancesAppsPower, InstancesAppsView),
    (InstancesAppsConsole, InstancesAppsView),
];

pub fn supports(permission: Permission) -> bool {
    DEFAULT_GUEST
        .iter()
        .chain(OPT_IN)
        .any(|p| *p as u16 == permission as u16)
}

pub fn defaults() -> Bitfield {
    let mut mask = Bitfield::default();
    for permission in DEFAULT_GUEST {
        mask.include(&Bitfield::flag(*permission));
    }
    mask
}

pub fn guest() -> Bitfield {
    let mut mask = defaults();
    for permission in OPT_IN {
        mask.include(&Bitfield::flag(*permission));
    }
    mask
}

pub fn management() -> Bitfield {
    let mut mask = Bitfield::default();
    for bit in [RENAME, MEMBERS, INVITE, EDIT_GRANTS, REMOVE, OVERRIDES] {
        mask.include(&Bitfield::from_bit(bit));
    }
    mask
}

pub fn all() -> Bitfield {
    let mut mask = guest();
    mask.include(&management());
    mask
}

pub fn validate(mask: &Bitfield) -> Result<(), AccessError> {
    if !all().contains_all(mask) {
        return Err(AccessError::Validation("Unknown workspace permissions"));
    }
    if mask.intersects(&guest()) && !mask.contains(InstancesView) {
        return Err(AccessError::Validation(
            "Guest permissions require instance visibility",
        ));
    }
    for &(action, read) in DEPENDENCIES {
        if mask.contains(action) && !mask.contains(read) {
            return Err(AccessError::Validation(
                "Include the corresponding view permission",
            ));
        }
    }
    if [INVITE, EDIT_GRANTS, REMOVE, OVERRIDES]
        .iter()
        .any(|bit| mask.contains_bit(*bit))
        && !mask.contains_bit(MEMBERS)
    {
        return Err(AccessError::Validation(
            "Managing members requires member visibility",
        ));
    }
    Ok(())
}

pub fn effective(base: &Bitfield, allowed: &Bitfield, denied: &Bitfield) -> Bitfield {
    let mut mask = base.clone();
    mask.include(allowed);
    mask.exclude(denied);
    mask.intersect(&guest());
    normalize(mask)
}

// Check dependencies after merging roles and after applying instance overrides.
pub fn normalize(mut mask: Bitfield) -> Bitfield {
    if !mask.contains(InstancesView) {
        return Bitfield::default();
    }
    for &(action, read) in DEPENDENCIES {
        if !mask.contains(read) {
            mask.exclude(&Bitfield::flag(action));
        }
    }
    mask
}

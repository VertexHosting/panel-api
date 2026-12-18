// Workspace bitfields live on membership records and are never merged with
// platform roles. Reuse the guest action numbers so both surfaces agree.
use super::{
    Bitfield,
    Permission::{self, *},
};
use crate::services::access::Error;

pub const RENAME: u16 = 160;
pub const MEMBERS: u16 = 161;
pub const INVITE: u16 = 162;
pub const EDIT_GRANTS: u16 = 163;
pub const REMOVE: u16 = 164;
pub const OVERRIDES: u16 = 165;

const GUEST: &[Permission] = &[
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

pub fn guest() -> Bitfield {
    let mut mask = Bitfield::default();
    for permission in GUEST {
        mask.include(&Bitfield::flag(*permission));
    }
    mask
}

pub fn all() -> Bitfield {
    let mut mask = guest();
    for bit in [RENAME, MEMBERS, INVITE, EDIT_GRANTS, REMOVE, OVERRIDES] {
        mask.include(&Bitfield::from_bit(bit));
    }
    mask
}

pub fn validate(mask: &Bitfield) -> Result<(), Error> {
    if !all().contains_all(mask) {
        return Err(Error::Validation("Unknown workspace permissions"));
    }
    if GUEST.iter().any(|flag| mask.contains(*flag)) && !mask.contains(InstancesView) {
        return Err(Error::Validation(
            "Guest permissions require instance visibility",
        ));
    }
    for &(action, read) in DEPENDENCIES {
        if mask.contains(action) && !mask.contains(read) {
            return Err(Error::Validation(
                "Include the corresponding view permission",
            ));
        }
    }
    if [INVITE, EDIT_GRANTS, REMOVE, OVERRIDES]
        .iter()
        .any(|bit| mask.contains_bit(*bit))
        && !mask.contains_bit(MEMBERS)
    {
        return Err(Error::Validation(
            "Managing members requires member visibility",
        ));
    }
    Ok(())
}

const DEPENDENCIES: &[(Permission, Permission)] = &[
    (InstancesFilesWrite, InstancesFilesRead),
    (InstancesAgentManage, InstancesAgentView),
    (InstancesAppsManage, InstancesAppsView),
    (InstancesAppsPower, InstancesAppsView),
    (InstancesAppsConsole, InstancesAppsView),
];

pub fn effective(base: &Bitfield, allowed: &Bitfield, denied: &Bitfield) -> Bitfield {
    let mut mask = guest();
    let mut grants = base.clone();
    grants.include(allowed);
    grants.exclude(denied);

    // Return only guest actions, never membership controls or panel grants.
    for permission in GUEST {
        if !grants.contains(*permission) {
            mask.exclude(&Bitfield::flag(*permission));
        }
    }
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

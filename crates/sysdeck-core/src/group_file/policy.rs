//! Which groups may have their members changed, and which are never touched.

use super::{GID_MAX, GID_MIN};

/// Groups whose members may be changed: what a person is put in to use a device or a service,
/// and none of which is worth root.
pub const ORDINARY: [&str; 11] = [
    "audio",
    "video",
    "input",
    "render",
    "dialout",
    "plugdev",
    "networkmanager",
    "lp",
    "scanner",
    "cdrom",
    "users",
];

/// Groups that are worth root, or hold what is: never changed here, whatever their gid, because
/// a group of that name made by hand is as good to an attacker as the real one.
pub const POWERFUL: [&str; 23] = [
    "root",
    "wheel",
    "sudo",
    "admin",
    "docker",
    "podman",
    "disk",
    "adm",
    "shadow",
    "kvm",
    "kmem",
    "libvirt",
    "libvirtd",
    "lxd",
    "incus",
    "incus-admin",
    "systemd-journal",
    "sys",
    "daemon",
    "bin",
    "staff",
    "polkituser",
    "polkitd",
];

/// What every group of sysdeck's own services starts with: their members could write what the
/// services write, so these are as untouchable as the groups worth root.
const OWN_PREFIX: &str = "sysdeck-";

/// Whether the group is worth root, or is one of the groups of the services of sysdeck.
pub fn is_powerful(name: &str) -> bool {
    POWERFUL.contains(&name) || name.starts_with(OWN_PREFIX)
}

/// Whether the members of a group may be changed: it is on the list of ordinary groups, or it was
/// made here, and it is not worth root.
pub fn changeable(name: &str, gid: u32) -> bool {
    !is_powerful(name) && (ORDINARY.contains(&name) || (GID_MIN..=GID_MAX).contains(&gid))
}

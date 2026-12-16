//! What the LVM tab asks of the system: the actions, and what is asked about each.

pub(crate) mod guard;

pub use crate::{candidates::Pinned, udisks::Trouble};

/// The group as the user saw it when confirming.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupGuard {
    pub uuid: String,
}

/// The volume as the user saw it when confirming.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeGuard {
    pub uuid: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    CreateGroup {
        name: String,
        members: Vec<Pinned>,
    },
    DeleteGroup {
        group: String,
        guard: GroupGuard,
    },
    AddDevice {
        group: String,
        member: Pinned,
    },
    /// Takes a device that no volume uses out of the group, and wipes its mark.
    RemoveDevice {
        group: String,
        block: String,
    },
    /// Moves what the volumes keep on a device to the others of the group.
    EmptyDevice {
        group: String,
        block: String,
    },
    CreateVolume {
        group: String,
        name: String,
        size: u64,
    },
    DeleteVolume {
        volume: String,
        guard: VolumeGuard,
    },
    /// Makes the volume bigger, and then the filesystem on it, if it has one (`filesystem`
    /// is the block device of the volume then).
    GrowVolume {
        volume: String,
        new_size: u64,
        filesystem: Option<String>,
        guard: VolumeGuard,
    },
    Activate {
        volume: String,
    },
    Deactivate {
        volume: String,
    },
    Snapshot {
        volume: String,
        name: String,
        size: u64,
    },
}

#[cfg(test)]
pub(crate) mod tests;

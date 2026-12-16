//! What the Btrfs tab asks of the system: the actions, and the checks made before each.

pub(crate) mod guard;

pub use crate::{candidates::Pinned, udisks::Trouble};

/// The filesystem as the user saw it when confirming.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsGuard {
    pub uuid: String,
}

/// The subvolume as the user saw it: where it is and which it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubvolumePin {
    pub id: u64,
    pub path: String,
}

/// The levels of data and metadata a filesystem is made with, and the fewest devices each
/// takes. Metadata is `dup` by default on one device.
pub const DATA_LEVELS: [(&str, usize); 6] = [
    ("single", 1),
    ("raid1", 2),
    ("raid0", 2),
    ("raid10", 4),
    ("raid5", 2),
    ("raid6", 3),
];
pub const METADATA_LEVELS: [(&str, usize); 7] = [
    ("dup", 1),
    ("single", 1),
    ("raid1", 2),
    ("raid0", 2),
    ("raid10", 4),
    ("raid5", 2),
    ("raid6", 3),
];

pub fn fewest(levels: &[(&str, usize)], level: &str) -> Option<usize> {
    levels.iter().find(|(l, _)| *l == level).map(|(_, n)| *n)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    CreateFilesystem {
        label: String,
        data: String,
        metadata: String,
        members: Vec<Pinned>,
    },
    AddDevice {
        fs: String,
        guard: FsGuard,
        member: Pinned,
    },
    RemoveDevice {
        fs: String,
        guard: FsGuard,
        block: String,
    },
    CreateSubvolume {
        fs: String,
        guard: FsGuard,
        name: String,
    },
    Snapshot {
        fs: String,
        guard: FsGuard,
        source: SubvolumePin,
        dest: String,
        read_only: bool,
    },
    RemoveSubvolume {
        fs: String,
        guard: FsGuard,
        subvolume: SubvolumePin,
    },
    SetLabel {
        fs: String,
        guard: FsGuard,
        label: String,
    },
}

#[cfg(test)]
pub(crate) mod tests;

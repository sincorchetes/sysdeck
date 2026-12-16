//! What the RAID tab asks of the system: the actions, and what is asked about each.

pub(crate) mod guard;

pub use crate::{candidates::Pinned, udisks::Trouble};

/// The array as the user saw it when confirming.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayGuard {
    pub uuid: String,
    pub level: String,
}

/// What `RequestSyncAction` can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    Check,
    Repair,
    Idle,
}

impl SyncAction {
    pub fn word(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Repair => "repair",
            Self::Idle => "idle",
        }
    }
}

/// The levels an array is made at, with the fewest devices each takes.
pub const LEVELS: [(&str, usize); 6] = [
    ("raid1", 2),
    ("raid5", 3),
    ("raid6", 4),
    ("raid10", 2),
    ("raid0", 2),
    ("raid4", 3),
];

/// The fewest devices an array of this level takes.
pub fn fewest(level: &str) -> Option<usize> {
    LEVELS.iter().find(|(l, _)| *l == level).map(|(_, n)| *n)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Start {
        array: String,
    },
    Stop {
        array: String,
    },
    Sync {
        array: String,
        action: SyncAction,
    },
    AddMember {
        array: String,
        member: Pinned,
    },
    RemoveMember {
        array: String,
        block: String,
    },
    Create {
        level: String,
        name: String,
        /// In KiB; 0 leaves it to the system (and it must be 0 for `raid1`).
        chunk_kib: u32,
        members: Vec<Pinned>,
    },
    Delete {
        array: String,
        guard: ArrayGuard,
    },
}

#[cfg(test)]
pub(crate) mod tests;

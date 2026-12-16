//! What the panel asks of the system, as a trait, so that the panel is tried against a fake
//! and the real one (`bus`) is tried against a fake UDisks2.

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

use super::model::Snapshot;

pub(crate) mod guard;
pub use guard::is_candidate;

pub use crate::udisks::Trouble;

/// A device as the user saw it when choosing it: what it was and how big, so that a device
/// that is something else by the time it is used is not touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub block: String,
    pub device: String,
    pub size: u64,
}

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

pub trait Storage: Send + Sync {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;
    /// Says on `events` whenever something of UDisks2 changes, for as long as it is open.
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
}

#[cfg(test)]
pub(crate) mod tests;

//! What the panel knows about the RAID arrays.

use crate::blocks::Blocks;

/// Most arrays listed, and most members of one.
pub const MAX_ARRAYS: usize = 32;
pub const MAX_MEMBERS: usize = 64;

/// One device of an array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// The block device, if UDisks2 has an object for it (a missing disk has none).
    pub block: Option<String>,
    pub device: String,
    /// The place it has in the array; negative when it is a spare or has none.
    pub slot: i32,
    /// `in_sync`, `spare`, `faulty`, `write_mostly`...
    pub states: Vec<String>,
    pub read_errors: u64,
}

impl Member {
    pub fn is_spare(&self) -> bool {
        self.states.iter().any(|s| s == "spare")
    }

    pub fn is_faulty(&self) -> bool {
        self.states.iter().any(|s| s == "faulty")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Array {
    /// The object of UDisks2, which is what is asked for.
    pub path: String,
    pub name: String,
    pub uuid: String,
    /// `raid0`, `raid1`, `raid5`, `raid6`, `raid10`...
    pub level: String,
    pub size: u64,
    pub running: bool,
    /// How many devices are missing for the array to be whole.
    pub degraded: u32,
    /// How many it should have.
    pub devices: u32,
    /// `idle`, `check`, `repair`, `resync`, `recover`, `reshape`, or nothing when stopped.
    pub sync_action: String,
    /// How much of the work is done, from 0 to 1000.
    pub sync_permille: u16,
    /// The block device that is the array, when it is running.
    pub face: Option<String>,
    pub device: String,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub arrays: Vec<Array>,
    pub blocks: Blocks,
}

impl Snapshot {
    pub fn array(&self, path: &str) -> Option<&Array> {
        self.arrays.iter().find(|array| array.path == path)
    }
}

#[cfg(test)]
mod tests;

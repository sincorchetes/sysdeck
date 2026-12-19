//! What the layer knows of a volume: the pin it was given and what a live read says now.

use std::fmt;

use crate::{
    error::SnapError,
    limits::PoolUse,
    name::{LvmName, SnapshotName},
};

const UUID_LEN: usize = 38;

/// The uuid of an LV, `lvs -o lv_uuid`: the identity that a name alone cannot give.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LvUuid(String);

impl LvUuid {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        let shaped =
            text.len() == UUID_LEN && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if shaped {
            Ok(Self(text.to_owned()))
        } else {
            Err(SnapError::Invalid(
                "an LV uuid is 38 letters, digits and dashes",
            ))
        }
    }
}

impl fmt::Display for LvUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A volume pinned by name **and** uuid when the profile is applied; re-read before every step
/// that acts on it, so that what the user chose is what is snapshotted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LvRef {
    pub vg: LvmName,
    pub lv: LvmName,
    pub uuid: LvUuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsKind {
    Ext4,
    Xfs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// Fixed reserved size, copy on write.
    Classic,
    /// Space from the pool; made with skip-activation, so it needs `-K` before it mounts.
    Thin,
}

/// A live read of the origin, taken at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub at: LvRef,
    pub bytes: u64,
    pub fs: FsKind,
    pub layer: Layer,
    /// Free bytes of the volume group (classic).
    pub vg_free: u64,
    /// Use of the thin pool (thin).
    pub pool: Option<PoolUse>,
}

/// What to make: `size` is `Some` for a classic snapshot and `None` for a thin one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub origin: LvRef,
    pub name: SnapshotName,
    pub size: Option<u64>,
}

/// A snapshot that exists, pinned by name and uuid, as removal needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapRef {
    pub vg: LvmName,
    pub name: SnapshotName,
    pub uuid: LvUuid,
}

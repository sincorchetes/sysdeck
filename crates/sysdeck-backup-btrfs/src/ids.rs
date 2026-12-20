//! The identity of a subvolume and of a snapshot of ours: what was seen of it, which is what it is
//! told apart by from another made later with the same name.

use std::fmt;

use sysdeck_backup_snap::{FsUuid, SnapError, SnapshotName};

/// The UUID of a subvolume, as `btrfs` prints it: lower case, `8-4-4-4-12`. (It is not always the
/// shape of a version 4 UUID, and is only read as text here.)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubvolUuid(String);

impl SubvolUuid {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        FsUuid::new(text)
            .map(|uuid| Self(uuid.as_str().to_owned()))
            .map_err(|_| SnapError::Invalid("a subvolume is told apart by its UUID, in lower case"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SubvolUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A snapshot of ours as it was read: where it is (the file system and the name, in our folder), which
/// subvolume it is (`id` and `uuid`) and which one it is a snapshot of (`parent`, which `btrfs`
/// records by itself and which nobody can write).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SnapRef {
    pub fs: FsUuid,
    pub name: SnapshotName,
    pub id: u64,
    pub uuid: SubvolUuid,
    pub parent: SubvolUuid,
}

impl SubvolUuid {
    /// A UUID made of a number, well made by construction: for the fake of the tests.
    pub(crate) fn numbered(n: u64) -> Self {
        Self(format!("00000000-0000-0000-0000-{n:012x}"))
    }
}

/// What a subvolume is told apart by: the `id` and the `uuid` that were seen, which is what the
/// snapshot is made of and what the class that makes it is given (nothing else of what was read).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pin {
    pub id: u64,
    pub uuid: SubvolUuid,
}

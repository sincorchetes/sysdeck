//! What a repository tells: snapshots, the entries of a folder, the result of a check.
//! Every text in these values already went through [`sanitize`](crate::sanitize).

use crate::{
    error::RepoError,
    id::{NodeId, SnapshotId},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotInfo {
    pub id: SnapshotId,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub host: String,
    /// The paths the snapshot was made of, at most `MAX_PATHS_PER_SNAPSHOT`.
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    Symlink,
    /// A device, a FIFO or a socket: listed, never restored.
    Special,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    pub node: Option<NodeId>,
}

/// What the record of one entry of a snapshot says, for the program that writes it back. **The
/// repository chose every value here**, so none of it is to be trusted: the mode may carry setuid, the
/// owner may be root, the link may point anywhere, and what an entry is called is not here at all (a name
/// that is not plain is hidden by the listing). Nothing in it is cleaned, because the writer applies its
/// own rules to the exact values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInfo {
    pub kind: EntryKind,
    /// Bytes of a file; 0 for anything else.
    pub size: u64,
    /// The permission bits and setuid, setgid and sticky (`0o7777`), as recorded; 0 if it has none.
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    /// Seconds since the Unix epoch, if the record has one.
    pub mtime: Option<i64>,
    /// Where a symbolic link points, as recorded; `None` for a link whose target is not text (it
    /// cannot be restored) and for anything that is not a link. At most `MAX_PATH_BYTES`.
    pub link: Option<String>,
    /// The id of the content of a file, or of the tree of a folder: what the confirmation pins.
    pub id: Option<NodeId>,
    /// How many extended attributes the record has. They are never read back, only counted.
    pub xattrs: u32,
}

/// The entries of a folder with the whole record of each, in one read: what the writer of a restore
/// walks, so that the repository is not opened once for each entry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeListing {
    pub entries: Vec<(String, NodeInfo)>,
    /// There were more entries than the limit; the rest is not shown.
    pub truncated: bool,
    /// Entries left out because their name is not plain.
    pub hidden_names: u32,
}

/// One folder of a snapshot, cut at `MAX_ENTRIES_PER_DIR`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub entries: Vec<TreeEntry>,
    /// There were more entries than the limit; the rest is not shown.
    pub truncated: bool,
    /// Entries left out because their name has a control character.
    pub hidden_names: u32,
}

/// How much of the data a `check` reads, as a percentage of the packs (1 to 100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckScope {
    /// The structure and the index only.
    Structure,
    /// The structure, and a random subset of the pack files read and verified.
    ReadData(u8),
}

impl CheckScope {
    pub fn read_data(percent: u8) -> Result<Self, RepoError> {
        if (1..=100).contains(&percent) {
            Ok(Self::ReadData(percent))
        } else {
            Err(RepoError::InvalidInput("percent is 1 to 100"))
        }
    }
}

/// What a check found. A damaged repository is a report, not an error: the check ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CheckReport {
    pub errors: u32,
    pub warnings: u32,
}

impl CheckReport {
    /// No errors; warnings alone (leftovers of a prune, for one) do not fail a check.
    pub fn is_clean(&self) -> bool {
        self.errors == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subset_is_one_to_a_hundred_percent() {
        assert_eq!(CheckScope::read_data(1), Ok(CheckScope::ReadData(1)));
        assert_eq!(CheckScope::read_data(100), Ok(CheckScope::ReadData(100)));
        assert!(CheckScope::read_data(0).is_err());
        assert!(CheckScope::read_data(101).is_err());
    }

    #[test]
    fn warnings_do_not_fail_a_check() {
        assert!(
            CheckReport {
                errors: 0,
                warnings: 2
            }
            .is_clean()
        );
        assert!(
            !CheckReport {
                errors: 1,
                warnings: 0
            }
            .is_clean()
        );
    }
}

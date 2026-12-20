//! A snapshot of ours, `pool/dataset@sysdeck-bak-<UTC time>-<run id>`, and what is known of it: its
//! guid, which is what it is told apart by from a snapshot of the same name that somebody made after
//! this one was destroyed.

use std::fmt;

use sysdeck_backup_snap::{RunId, SnapError, SnapshotName, ZfsName};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Snapshot {
    dataset: ZfsName,
    name: SnapshotName,
}

impl Snapshot {
    pub fn new(dataset: ZfsName, name: SnapshotName) -> Self {
        Self { dataset, name }
    }

    /// Only the exact shape: a snapshot that merely begins like ours is not ours.
    pub fn parse(text: &str) -> Result<Self, SnapError> {
        let (dataset, name) = text
            .rsplit_once('@')
            .ok_or(SnapError::Invalid("a snapshot is written dataset@name"))?;
        Ok(Self {
            dataset: ZfsName::new(dataset)?,
            name: SnapshotName::parse(name)?,
        })
    }

    pub fn dataset(&self) -> &ZfsName {
        &self.dataset
    }

    pub fn name(&self) -> &SnapshotName {
        &self.name
    }

    pub fn run(&self) -> RunId {
        self.name.run()
    }
}

impl fmt::Display for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.dataset, self.name)
    }
}

/// A snapshot of ours as one live read shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapRef {
    pub snapshot: Snapshot,
    pub guid: u64,
}

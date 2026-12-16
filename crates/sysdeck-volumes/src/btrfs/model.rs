//! What the panel knows about the Btrfs filesystems.

use crate::blocks::Blocks;

/// Most filesystems listed, and most devices and subvolumes of one.
pub const MAX_FILESYSTEMS: usize = 16;
pub const MAX_DEVICES: usize = 32;
pub const MAX_SUBVOLUMES: usize = 256;

/// A subvolume (a snapshot is one too), by the path it has inside the filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subvolume {
    pub id: u64,
    pub parent: u64,
    pub path: String,
}

/// A device of a filesystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub block: String,
    pub device: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fs {
    /// The object UDisks2 is asked about: the block of one of its devices.
    pub block: String,
    pub device: String,
    pub label: String,
    pub uuid: String,
    pub members: Vec<Member>,
    pub used: u64,
    pub mounts: Vec<String>,
    /// Only known while it is mounted: UDisks2 reads them from the mount.
    pub subvolumes: Vec<Subvolume>,
}

impl Fs {
    pub fn is_mounted(&self) -> bool {
        !self.mounts.is_empty()
    }

    pub fn size(&self) -> u64 {
        self.members.iter().map(|m| m.size).sum()
    }
}

/// A line of the list: a filesystem or one of its subvolumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Fs(usize),
    Subvolume(usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub filesystems: Vec<Fs>,
    pub blocks: Blocks,
}

impl Snapshot {
    pub fn fs(&self, block: &str) -> Option<&Fs> {
        self.filesystems.iter().find(|fs| fs.block == block)
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (f, fs) in self.filesystems.iter().enumerate() {
            rows.push(Row::Fs(f));
            rows.extend((0..fs.subvolumes.len()).map(|s| Row::Subvolume(f, s)));
        }
        rows
    }

    /// What a line is called, to find it again after a new reading.
    pub fn key(&self, row: Row) -> Option<String> {
        match row {
            Row::Fs(f) => Some(self.filesystems.get(f)?.block.clone()),
            Row::Subvolume(f, s) => {
                let fs = self.filesystems.get(f)?;
                Some(format!("{}#{}", fs.block, fs.subvolumes.get(s)?.id))
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

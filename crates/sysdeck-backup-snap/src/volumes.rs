//! The volumes that may be backed up: `vg/lv`, one per line, in a file that root owns, and
//! optionally, after one space, the path the volume has on the machine (`vg0/home /home`). A ZFS
//! dataset is written `zfs:pool/dataset` (see [`Source`]). It is the authority on **what** is
//! copied and under which name it is recorded, and it is held by the privileged side, not by the
//! driver of a run: the class that makes snapshots refuses any volume that is not in it, whoever
//! asks, and the copy takes the recorded path from here and from nobody else.

use crate::{
    btrfs_name::BTRFS_PREFIX,
    error::SnapError,
    name::LvmName,
    source::{Source, ZFS_PREFIX},
};

/// More than this is not a list somebody wrote for backups.
pub const MAX_VOLUMES: usize = 256;
const MAX_RECORDED: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolumeList {
    sources: Vec<Source>,
    /// The logical volumes among them, as pairs: what the layer of LVM goes through.
    lvm: Vec<(LvmName, LvmName)>,
    /// The path of each source, in the same order; `None` when the line has none.
    recorded: Vec<Option<String>>,
}

impl VolumeList {
    /// Blank lines and lines that start with `#` are skipped; every other line is exactly
    /// `vg/lv`, or `vg/lv` and a space and an absolute path, with nothing around it, and each
    /// volume is there once. **A ZFS dataset is refused here**: the layer of ZFS is not on, and a
    /// list that has one is not read as if it had none.
    pub fn parse(text: &str) -> Result<Self, SnapError> {
        Self::read(
            text,
            Kinds {
                zfs: false,
                btrfs: false,
            },
        )
    }

    /// The same, with ZFS datasets (`zfs:pool/dataset`) allowed. **A Btrfs subvolume is refused**: the
    /// layer of Btrfs is not on, and a list that has one is not read as if it had none.
    pub fn parse_sources(text: &str) -> Result<Self, SnapError> {
        Self::read(
            text,
            Kinds {
                zfs: true,
                btrfs: false,
            },
        )
    }

    /// The same, with Btrfs subvolumes (`btrfs:<uuid>/<subvolume>`) allowed too.
    pub fn parse_all(text: &str) -> Result<Self, SnapError> {
        Self::read(
            text,
            Kinds {
                zfs: true,
                btrfs: true,
            },
        )
    }

    fn read(text: &str, kinds: Kinds) -> Result<Self, SnapError> {
        let mut list = Self::default();
        // Split on the end of line and nothing else: a carriage return is part of a name that is
        // then refused, not a second way to end a line.
        for line in text
            .split('\n')
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (volume, path) = match line.split_once(' ') {
                Some((volume, path)) => (volume, Some(recorded_path(path)?)),
                None => (line, None),
            };
            if !kinds.zfs && volume.starts_with(ZFS_PREFIX) {
                return Err(SnapError::Invalid("the layer of ZFS is not on"));
            }
            if !kinds.btrfs && volume.starts_with(BTRFS_PREFIX) {
                return Err(SnapError::Invalid("the layer of Btrfs is not on"));
            }
            let source = Source::parse(volume)?;
            if list.sources.contains(&source) {
                return Err(SnapError::Invalid("a volume is listed once"));
            }
            if list.sources.len() == MAX_VOLUMES {
                return Err(SnapError::Invalid("too many volumes"));
            }
            if let Source::Lvm { vg, lv } = &source {
                list.lvm.push((vg.clone(), lv.clone()));
            }
            list.sources.push(source);
            list.recorded.push(path);
        }
        Ok(list)
    }

    /// Whether the list has this source, of whatever kind.
    pub fn contains_source(&self, source: &Source) -> bool {
        self.sources.contains(source)
    }

    pub fn contains(&self, vg: &LvmName, lv: &LvmName) -> bool {
        self.lvm.iter().any(|(v, l)| v == vg && l == lv)
    }

    /// The path the volume is recorded under, if its line has one.
    pub fn recorded(&self, vg: &LvmName, lv: &LvmName) -> Option<&str> {
        self.recorded_of(&Source::lvm(vg, lv))
    }

    /// The path a source is recorded under, if its line has one.
    pub fn recorded_of(&self, source: &Source) -> Option<&str> {
        let at = self.sources.iter().position(|s| s == source)?;
        self.recorded.get(at)?.as_deref()
    }

    /// The logical volumes, which are what the layer of LVM makes snapshots of.
    pub fn iter(&self) -> impl Iterator<Item = &(LvmName, LvmName)> {
        self.lvm.iter()
    }

    /// Everything that is backed up, of every kind, in the order of the list.
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.sources.iter()
    }

    pub fn len(&self) -> usize {
        self.sources.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }
}

/// An absolute path in its plain form: no empty, `.` or `..` part and no control character, so
/// that what is recorded in a snapshot is a name and never a way to somewhere else.
fn recorded_path(text: &str) -> Result<String, SnapError> {
    let plain = text.len() <= MAX_RECORDED
        && text.starts_with('/')
        && !text.chars().any(char::is_control)
        && (text == "/"
            || text[1..]
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != ".."));
    if plain {
        Ok(text.to_owned())
    } else {
        Err(SnapError::Invalid("a recorded path is absolute and plain"))
    }
}

/// Which kinds of source a list may have: what is not on is refused, not skipped.
#[derive(Clone, Copy)]
struct Kinds {
    zfs: bool,
    btrfs: bool,
}

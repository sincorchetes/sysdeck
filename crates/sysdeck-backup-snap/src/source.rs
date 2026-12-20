//! What is backed up, and under which name: a logical volume (`vg/lv`), a ZFS dataset
//! (`zfs:pool/dataset`) or a Btrfs subvolume (`btrfs:<uuid>/<subvolume>`). They can never be mistaken for each other: the prefixes have a `:`
//! that no LVM name can hold, and each is written with its prefix everywhere (the list of root's, the
//! lines of `Status`, the file of the calendar).

use std::fmt;

use crate::{
    btrfs_name::{self, BTRFS_PREFIX, FsUuid, SubvolumePath},
    error::SnapError,
    name::LvmName,
};

/// The longest name of a dataset (`MAXNAMELEN` is 256 with its end).
const MAX_ZFS_NAME: usize = 255;
/// The most levels a dataset is made of, the pool included.
const MAX_ZFS_DEPTH: usize = 32;
/// What a ZFS dataset is written with here: the prefix of a source of that kind.
pub const ZFS_PREFIX: &str = "zfs:";

/// A ZFS dataset (`pool/a/b`), in the **strict** grammar that is used here, which is less than what
/// ZFS allows: every level begins with a letter or a digit and has letters, digits and `_ . : -`
/// only. A dataset outside of it (spaces and such) is refused with a clear message, not escaped.
/// Neither a snapshot (`@`) nor a bookmark (`#`) can be named: they are not datasets.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ZfsName(String);

impl ZfsName {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        if text.is_empty() || text.len() > MAX_ZFS_NAME {
            return Err(SnapError::Invalid("a dataset is 1 to 255 characters"));
        }
        let levels: Vec<&str> = text.split('/').collect();
        if levels.len() > MAX_ZFS_DEPTH {
            return Err(SnapError::Invalid("a dataset has at most 32 levels"));
        }
        let level = |part: &str| {
            part.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c))
        };
        if !levels.iter().all(|part| level(part)) {
            return Err(SnapError::Invalid(
                "a dataset has levels that begin with a letter or digit and hold letters, digits and _ . : - only",
            ));
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The pool: the first level.
    pub fn pool(&self) -> &str {
        self.0.split('/').next().unwrap_or_default()
    }
}

impl fmt::Display for ZfsName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One thing that is backed up.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    Lvm {
        vg: LvmName,
        lv: LvmName,
    },
    Zfs(ZfsName),
    /// A subvolume of a Btrfs file system, by the UUID of the file system and its path in it.
    Btrfs {
        fs: FsUuid,
        subvolume: SubvolumePath,
    },
}

impl Source {
    /// `vg/lv`, `zfs:pool/dataset` or `btrfs:<uuid>/<subvolume>`, and nothing else around it.
    pub fn parse(text: &str) -> Result<Self, SnapError> {
        if let Some(rest) = text.strip_prefix(BTRFS_PREFIX) {
            let (fs, subvolume) = btrfs_name::split(rest)?;
            return Ok(Self::Btrfs { fs, subvolume });
        }
        if let Some(dataset) = text.strip_prefix(ZFS_PREFIX) {
            return ZfsName::new(dataset).map(Self::Zfs);
        }
        let (vg, lv) = text.split_once('/').ok_or(SnapError::Invalid(
            "a source is written vg/lv, zfs:pool/dataset or btrfs:<uuid>/<subvolume>",
        ))?;
        Ok(Self::Lvm {
            vg: LvmName::new(vg)?,
            lv: LvmName::new(lv)?,
        })
    }

    pub fn lvm(vg: &LvmName, lv: &LvmName) -> Self {
        Self::Lvm {
            vg: vg.clone(),
            lv: lv.clone(),
        }
    }

    /// The name of the file in which the calendar keeps what it knows of this source: **one name for
    /// one source**. An LVM volume is `vg~lv` (as it always was); a dataset is `zfs=pool~a~b`: the
    /// `=` is in no LVM name and no dataset, and the `~` that stands for each `/` is in none either,
    /// so two different sources cannot have the same file.
    pub fn file_name(&self) -> String {
        match self {
            Self::Lvm { vg, lv } => format!("{vg}~{lv}"),
            Self::Zfs(name) => format!("zfs={}", name.as_str().replace('/', "~")),
            Self::Btrfs { fs, subvolume } => {
                format!("btrfs={fs}~{}", subvolume.as_str().replace('/', "~"))
            }
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lvm { vg, lv } => write!(f, "{vg}/{lv}"),
            Self::Zfs(name) => write!(f, "{ZFS_PREFIX}{name}"),
            Self::Btrfs { fs, subvolume } => write!(f, "{BTRFS_PREFIX}{fs}/{subvolume}"),
        }
    }
}

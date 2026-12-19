//! The volumes that may be backed up: `vg/lv`, one per line, in a file that root owns. It is the
//! authority on **what** is copied, and it is held by the privileged side, not by the driver of a
//! run: the class that makes snapshots refuses any volume that is not in it, whoever asks.

use crate::{error::SnapError, name::LvmName};

/// More than this is not a list somebody wrote for backups.
pub const MAX_VOLUMES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolumeList {
    entries: Vec<(LvmName, LvmName)>,
}

impl VolumeList {
    /// Blank lines and lines that start with `#` are skipped; every other line is exactly
    /// `vg/lv`, with nothing around it, and each volume is there once.
    pub fn parse(text: &str) -> Result<Self, SnapError> {
        let mut entries: Vec<(LvmName, LvmName)> = Vec::new();
        // Split on the end of line and nothing else: a carriage return is part of a name that is
        // then refused, not a second way to end a line.
        for line in text
            .split('\n')
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (vg, lv) = line
                .split_once('/')
                .ok_or(SnapError::Invalid("a volume is written vg/lv"))?;
            let entry = (LvmName::new(vg)?, LvmName::new(lv)?);
            if entries.contains(&entry) {
                return Err(SnapError::Invalid("a volume is listed once"));
            }
            if entries.len() == MAX_VOLUMES {
                return Err(SnapError::Invalid("too many volumes"));
            }
            entries.push(entry);
        }
        Ok(Self { entries })
    }

    pub fn contains(&self, vg: &LvmName, lv: &LvmName) -> bool {
        self.entries.iter().any(|(v, l)| v == vg && l == lv)
    }

    pub fn iter(&self) -> impl Iterator<Item = &(LvmName, LvmName)> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

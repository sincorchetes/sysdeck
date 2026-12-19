//! The volumes that may be backed up: `vg/lv`, one per line, in a file that root owns, and
//! optionally, after one space, the path the volume has on the machine (`vg0/home /home`). It is
//! the authority on **what** is copied and under which name it is recorded, and it is held by the
//! privileged side, not by the driver of a run: the class that makes snapshots refuses any volume
//! that is not in it, whoever asks, and the copy takes the recorded path from here and from nobody
//! else.

use crate::{error::SnapError, name::LvmName};

/// More than this is not a list somebody wrote for backups.
pub const MAX_VOLUMES: usize = 256;
const MAX_RECORDED: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolumeList {
    entries: Vec<(LvmName, LvmName)>,
    /// The path of each entry, in the same order; `None` when the line has none.
    recorded: Vec<Option<String>>,
}

impl VolumeList {
    /// Blank lines and lines that start with `#` are skipped; every other line is exactly
    /// `vg/lv`, or `vg/lv` and a space and an absolute path, with nothing around it, and each
    /// volume is there once.
    pub fn parse(text: &str) -> Result<Self, SnapError> {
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
            let (vg, lv) = volume
                .split_once('/')
                .ok_or(SnapError::Invalid("a volume is written vg/lv"))?;
            let entry = (LvmName::new(vg)?, LvmName::new(lv)?);
            if list.entries.contains(&entry) {
                return Err(SnapError::Invalid("a volume is listed once"));
            }
            if list.entries.len() == MAX_VOLUMES {
                return Err(SnapError::Invalid("too many volumes"));
            }
            list.entries.push(entry);
            list.recorded.push(path);
        }
        Ok(list)
    }

    pub fn contains(&self, vg: &LvmName, lv: &LvmName) -> bool {
        self.entries.iter().any(|(v, l)| v == vg && l == lv)
    }

    /// The path the volume is recorded under, if its line has one.
    pub fn recorded(&self, vg: &LvmName, lv: &LvmName) -> Option<&str> {
        let at = self.entries.iter().position(|(v, l)| v == vg && l == lv)?;
        self.recorded[at].as_deref()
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

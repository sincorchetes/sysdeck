//! What `enable` writes down before a grant is applied: the owner, the group and the mode that
//! each path had, so that `disable` puts them back. A file of root's, one line for each path:
//!
//! ```text
//! sysdeck-grant before 1
//! 0 0 0644 /etc/group
//! ```
//!
//! It is read strictly: a file that is not exactly of this shape is not a record, and `disable`
//! says so instead of guessing.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::files::Meta;

const HEADER: &str = "sysdeck-grant before 1";
/// The paths of one grant: the repositories of a machine, or the booleans of a policy.
pub const MOST_PATHS: usize = 4096;
const LONGEST_PATH: usize = 4096;
/// The longest record there can be: every line with the longest numbers and the longest path.
pub const MOST_BYTES: usize = HEADER.len() + 1 + MOST_PATHS * (LONGEST_PATH + 28);

/// How a path was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Before {
    pub uid: u32,
    pub gid: u32,
    /// The twelve bits of the mode.
    pub mode: u32,
}

impl Before {
    pub fn of(meta: Meta) -> Self {
        Self {
            uid: meta.uid,
            gid: meta.gid,
            mode: meta.mode,
        }
    }
}

/// The paths of a grant, each as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record(BTreeMap<String, Before>);

impl Record {
    pub fn get(&self, path: &str) -> Option<Before> {
        self.0.get(path).copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Writes down how `path` was, unless it is written down already: what was there first is what
    /// is put back. Says whether it was added.
    pub fn add(&mut self, path: &str, before: Before) -> bool {
        if self.0.contains_key(path) || !is_path(path) {
            return false;
        }
        self.0.insert(path.to_owned(), before);
        true
    }

    pub fn render(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for (path, before) in &self.0 {
            let Before { uid, gid, mode } = before;
            let _ = writeln!(text, "{uid} {gid} {mode:04o} {path}");
        }
        text
    }

    pub fn parse(text: &str) -> Result<Self, &'static str> {
        if text.len() > MOST_BYTES {
            return Err("it is longer than a record");
        }
        let body = text
            .strip_prefix(HEADER)
            .and_then(|rest| rest.strip_prefix('\n'))
            .ok_or("it does not start as a record")?;
        let mut record = Self::default();
        if body.is_empty() {
            return Ok(record);
        }
        let lines = body.strip_suffix('\n').ok_or("its last line is cut")?;
        for line in lines.split('\n') {
            if record.len() == MOST_PATHS {
                return Err("it has more paths than a record");
            }
            let (path, before) = entry(line).ok_or("it has a line that is not of a record")?;
            if !record.add(path, before) {
                return Err("it has a path twice, or one that is not a path");
            }
        }
        Ok(record)
    }
}

fn entry(line: &str) -> Option<(&str, Before)> {
    let mut fields = line.splitn(4, ' ');
    let uid = number(fields.next()?)?;
    let gid = number(fields.next()?)?;
    let mode = fields.next()?;
    if mode.len() != 4 || !mode.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    let mode = u32::from_str_radix(mode, 8).ok()?;
    Some((fields.next()?, Before { uid, gid, mode }))
}

/// Digits only, with no sign and no zero in front.
fn number(text: &str) -> Option<u32> {
    let plain = text.bytes().all(|b| b.is_ascii_digit());
    let no_zero_in_front = text == "0" || !text.starts_with('0');
    (plain && no_zero_in_front).then(|| text.parse().ok())?
}

/// Absolute, of a length a path can have, and with nothing that would break a line.
pub fn is_path(path: &str) -> bool {
    path.starts_with('/') && path.len() <= LONGEST_PATH && !path.chars().any(char::is_control)
}

#[cfg(test)]
mod tests;

//! What names a Btrfs subvolume as a source: the **UUID of its file system**, which does not change
//! when it is mounted somewhere else or its disks are found in another order, and the path of the
//! subvolume **inside** that file system, in a grammar that is narrower than what Btrfs allows.

use std::fmt;

use crate::error::SnapError;

/// The longest path of a subvolume. With `btrfs=`, the UUID and the `~` of the file of the calendar
/// this is far less than the 255 bytes that a file name may have.
const MAX_PATH: usize = 200;
/// The most levels a path is made of.
const MAX_DEPTH: usize = 16;
/// What a source of this kind is written with.
pub const BTRFS_PREFIX: &str = "btrfs:";

/// The UUID of a Btrfs file system, as `blkid` and `btrfs filesystem show` print it: lower case,
/// `8-4-4-4-12` hexadecimal digits. One spelling, so that two spellings of one UUID cannot be two
/// sources.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FsUuid(String);

impl FsUuid {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        let groups: Vec<&str> = text.split('-').collect();
        let shape = [8, 4, 4, 4, 12];
        let good = groups.len() == shape.len()
            && groups.iter().zip(shape).all(|(group, len)| {
                group.len() == len
                    && group
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            });
        if good {
            Ok(Self(text.to_owned()))
        } else {
            Err(SnapError::Invalid(
                "a file system is named by its UUID in lower case (8-4-4-4-12 hexadecimal digits)",
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FsUuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The path of a subvolume from the top level of its file system (`@home`, `@/var`, `data/b`), never
/// the top level itself: a snapshot of the whole file system would hold every other subvolume's place
/// and our own folder. Every level begins with a letter, a digit, `@` or `_` and has letters,
/// digits and `_ . @ + -` only: no `.` or `..`, no hidden folder (the one that holds our snapshots
/// begins with a dot, so it can never be a source), no `~` and no `=` (the file of the calendar is
/// made of this path), no space and nothing that a shell, a table of mounts or a line of the protocol
/// would read in another way.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubvolumePath(String);

impl SubvolumePath {
    pub fn new(text: &str) -> Result<Self, SnapError> {
        let bad = SnapError::Invalid(
            "a subvolume is a path of levels that begin with a letter, a digit, @ or _ and hold letters, digits and _ . @ + - only",
        );
        if text.is_empty() || text.len() > MAX_PATH {
            return Err(SnapError::Invalid(
                "a subvolume path is 1 to 200 characters",
            ));
        }
        let levels: Vec<&str> = text.split('/').collect();
        if levels.len() > MAX_DEPTH {
            return Err(SnapError::Invalid("a subvolume path has at most 16 levels"));
        }
        let level = |part: &str| {
            part.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '@' || c == '_')
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.@+-".contains(c))
        };
        if levels.iter().all(|part| level(part)) {
            Ok(Self(text.to_owned()))
        } else {
            Err(bad)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SubvolumePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `<uuid>/<path>`: what follows the prefix.
pub(crate) fn split(text: &str) -> Result<(FsUuid, SubvolumePath), SnapError> {
    let (uuid, path) = text.split_once('/').ok_or(SnapError::Invalid(
        "a Btrfs source is written btrfs:<file system uuid>/<subvolume>",
    ))?;
    Ok((FsUuid::new(uuid)?, SubvolumePath::new(path)?))
}

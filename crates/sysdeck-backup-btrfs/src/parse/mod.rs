//! What `btrfs` and the table of mounts print, read **strictly** and bounded. The forms are those that
//! were seen on `btrfs-progs` 7.3 in a machine (`docs/design/backups.md`, "Btrfs, X2"): the text of
//! `subvolume show`, `subvolume list -u -q -R` and `filesystem usage -b`, which have no JSON, and the
//! lines of `mountinfo`. A number is digits; a UUID has one spelling; a line that is not in the form
//! asked is an error and never a guess, because what is read decides what is destroyed.

mod fs;
mod list;
mod mounts;
mod show;
mod usage;

pub use fs::{devices, fs_uuid};
pub use list::{Listed, listing};
pub(crate) use mounts::mounts;
pub use mounts::mounts_inside;
pub use show::{Flags, Show, show};
pub use usage::{Usage, usage};

/// The most that a command may print and be read.
pub const MOST_OUTPUT: usize = 4 * 1024 * 1024;
/// The most lines of a listing or of a table: more than any machine has subvolumes or mounts, and
/// what 4 MiB of the longest lines holds.
pub const MOST_LINES: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    TooMuch,
    /// It is not in the form that was asked for.
    Malformed,
}

/// A number as `btrfs` prints it: digits and nothing else.
pub(crate) fn number(text: &str) -> Result<u64, ParseError> {
    if text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::Malformed);
    }
    text.parse().map_err(|_| ParseError::Malformed)
}

pub(crate) fn bounded(text: &str) -> Result<(), ParseError> {
    if text.len() > MOST_OUTPUT {
        Err(ParseError::TooMuch)
    } else {
        Ok(())
    }
}

/// `-` is no UUID (a subvolume that is not a snapshot has no parent).
pub(crate) fn uuid_or_none(text: &str) -> Result<Option<crate::SubvolUuid>, ParseError> {
    if text == "-" {
        return Ok(None);
    }
    crate::SubvolUuid::new(text)
        .map(Some)
        .map_err(|_| ParseError::Malformed)
}

//! Whether the run has anything to freeze: the profile of root's, read with a bound and without
//! following a link. What cannot be read is **not** "nothing to freeze".

use std::fs::OpenOptions;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;
use sysdeck_backup_guest::{MAX_PROFILE_BYTES, parse_profile};

/// What a run does about the guests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// No file, or no machine in it: the unit is not asked.
    No,
    /// At least one machine: the snapshot is not made without the unit.
    Yes,
    /// There is a file that is not a profile (a link, too long, not text, not a profile): the run does
    /// not begin, since nothing says what the administrator wants frozen.
    Unknown,
}

pub fn need(path: &Path) -> Need {
    let flags = OFlags::NOFOLLOW
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC)
        .bits();
    let Ok(flags) = i32::try_from(flags) else {
        return Need::Unknown;
    };
    let file = match OpenOptions::new().read(true).custom_flags(flags).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Need::No,
        Err(_) => return Need::Unknown,
    };
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return Need::Unknown;
    }
    let mut text = String::new();
    let most = u64::try_from(MAX_PROFILE_BYTES).unwrap_or(u64::MAX);
    let read = file.take(most.saturating_add(1)).read_to_string(&mut text);
    if read.is_err() || text.len() as u64 > most {
        return Need::Unknown;
    }
    match parse_profile(&text) {
        Ok(machines) if machines.is_empty() => Need::No,
        Ok(_) => Need::Yes,
        Err(_) => Need::Unknown,
    }
}

#[cfg(test)]
mod tests;

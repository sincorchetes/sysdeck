//! Whether the socket that is about to be connected to is the one of the system.
//!
//! The socket must belong to `uid` (root's, for cupsd): only root can put a socket in `/run/cups`.
//! A service of the session that systemd gives a user namespace of its own (`ProtectSystem=strict`
//! and its kin, for a user unit) sees nothing but itself: root is not mapped, and everything that is
//! not the user's shows as the overflow user. There the owner cannot be read, so what makes the
//! socket trustworthy is checked instead: neither the socket nor the folder it is in nor the one
//! above it is ours, and nobody but their owner can write in those two folders, so a program of the
//! user could not have put the socket there. Where root is mapped the owner is checked as ever.
//!
//! The checks and the `connect` are steps on a path, which is safe only because no user can write
//! to those folders.

use std::{
    fs::{self, File, Metadata},
    io::Read,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::Path,
};

use crate::error::Error;

/// Where the namespace of this process says which ids it has.
const UID_MAP: &str = "/proc/self/uid_map";
/// The user this process runs as, as it sees it: what `/proc/self` belongs to.
const SELF: &str = "/proc/self";
/// A map has at most 340 lines of under 40 bytes.
const MOST_MAP: u64 = 16 * 1024;
/// Group and others may write.
const OTHERS_WRITE: u32 = 0o022;

pub fn check_owner(path: &Path, uid: u32) -> Result<(), Error> {
    let map = read_map();
    let me = fs::metadata(SELF).map(|meta| meta.uid()).ok();
    check_owner_as(path, uid, map.as_deref(), me)
}

/// The same, with the map of ids and the user of this process given (the tests give theirs).
pub(crate) fn check_owner_as(
    path: &Path,
    uid: u32,
    map: Option<&str>,
    me: Option<u32>,
) -> Result<(), Error> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_socket() {
        return Err(Error::UntrustedPeer);
    }
    if meta.uid() == uid {
        return Ok(());
    }
    // Only where `uid` cannot be seen at all, and the user is known: with no map, no answer.
    let hidden = map.is_some_and(|map| !maps(map, uid));
    let (Some(me), true) = (me, hidden) else {
        return Err(Error::UntrustedPeer);
    };
    if meta.uid() != me && above_is_closed(path, me)? {
        Ok(())
    } else {
        Err(Error::UntrustedPeer)
    }
}

/// Whether the folder of the socket and the folder above it are closed to everybody but their owner,
/// who is not this user.
fn above_is_closed(path: &Path, me: u32) -> Result<bool, Error> {
    let mut closed = true;
    for folder in path.ancestors().skip(1).take(2) {
        closed &= is_closed(&fs::symlink_metadata(folder)?, me);
    }
    Ok(closed)
}

fn is_closed(meta: &Metadata, me: u32) -> bool {
    meta.is_dir() && meta.uid() != me && meta.mode() & OTHERS_WRITE == 0
}

/// Whether the namespace has an id `uid` of its own.
pub(crate) fn maps(map: &str, uid: u32) -> bool {
    map.lines().any(|line| {
        let mut fields = line.split_whitespace().map(str::parse::<u64>);
        match (fields.next(), fields.next(), fields.next()) {
            (Some(Ok(inside)), Some(Ok(_)), Some(Ok(count))) => {
                u64::from(uid) >= inside && u64::from(uid) - inside < count
            }
            _ => false,
        }
    })
}

fn read_map() -> Option<String> {
    read_up_to(Path::new(UID_MAP), MOST_MAP)
}

/// What the file at `path` holds, no more than `most` bytes of it (the rest is not read).
fn read_up_to(path: &Path, most: u64) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(most)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

#[cfg(test)]
#[path = "owner_tests.rs"]
mod tests;

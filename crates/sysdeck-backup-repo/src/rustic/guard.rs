//! What is checked about the folder of the repository before anything is deleted: the marker
//! written at creation, the device it lives on, and the locks.

use super::errors;
use crate::{error::RepoError, id::RepoId, path::RepoPath, retention::Skip};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::{fs::MetadataExt, fs::OpenOptionsExt},
    path::PathBuf,
};

/// The file, inside the repository, that says "this is the repository of sysdeck" and holds
/// its id. An empty folder in the place of an unmounted disk does not have it.
pub(super) const MARKER: &str = "sysdeck-marker";
/// Created exclusively while a retention run holds the repository.
pub(super) const LOCK: &str = "sysdeck-lock";
const HEX_LEN: usize = 64;

pub(super) fn file(path: &RepoPath, name: &str) -> PathBuf {
    path.as_path().join(name)
}

pub(super) fn device(path: &RepoPath) -> Result<u64, RepoError> {
    fs::metadata(path.as_path())
        .map(|m| m.dev())
        .map_err(|_| RepoError::Unavailable)
}

/// Writes the marker (`0600`, never over an existing one).
pub(super) fn write_marker(path: &RepoPath, id: &RepoId) -> Result<(), RepoError> {
    let mut marker = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file(path, MARKER))
        .map_err(errors::io)?;
    marker.write_all(id.as_str().as_bytes()).map_err(errors::io)
}

/// Whether the marker is a regular file (not a link) holding exactly this id.
fn marker_matches(path: &RepoPath, id: &RepoId) -> bool {
    let marker = file(path, MARKER);
    let regular = fs::symlink_metadata(&marker).is_ok_and(|m| m.is_file());
    let mut text = String::new();
    let read = regular
        && File::open(&marker)
            .and_then(|f| f.take(HEX_LEN as u64 + 1).read_to_string(&mut text))
            .is_ok();
    read && text == id.as_str()
}

/// Another writer's lock (`locks/` of restic and rustic holds a file per lock) or a lock of
/// ours that was left over.
fn locked(path: &RepoPath, own_lock_held: bool) -> bool {
    let locks = fs::read_dir(file(path, "locks")).is_ok_and(|mut d| d.next().is_some());
    let ours = file(path, LOCK).exists();
    locks || (ours && !own_lock_held)
}

/// The first guard that fails, in the order of the record, or `None`.
pub(super) fn first_failure(
    path: &RepoPath,
    live: &RepoId,
    pin: &crate::retention::RepoPin,
    own_lock_held: bool,
) -> Result<Option<Skip>, RepoError> {
    if &pin.id != live {
        return Ok(Some(Skip::WrongRepository));
    }
    if !marker_matches(path, live) {
        return Ok(Some(Skip::MarkerMissing));
    }
    if device(path)? != pin.device {
        return Ok(Some(Skip::WrongDevice));
    }
    Ok(locked(path, own_lock_held).then_some(Skip::Locked))
}

/// Holds the lock file until dropped.
pub(super) struct LockGuard(PathBuf);

impl LockGuard {
    /// `None` if the lock is already there.
    pub(super) fn take(path: &RepoPath) -> Result<Option<Self>, RepoError> {
        let lock = file(path, LOCK);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&lock)
        {
            Ok(_) => Ok(Some(Self(lock))),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
            Err(_) => Err(RepoError::Io),
        }
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

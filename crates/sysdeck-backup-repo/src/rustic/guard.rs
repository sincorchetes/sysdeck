//! What is checked about the folder of the repository before anything is deleted: the marker
//! written at creation, the device it lives on, and the locks (ours, which serializes the runs
//! on a repository, and those of other tools).

use super::{errors, heard};
use crate::{error::RepoError, id::RepoId, path::RepoPath, retention::Skip};
use rustix::fs::OFlags;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{Read, Write},
    os::unix::{fs::MetadataExt, fs::OpenOptionsExt},
    path::PathBuf,
    sync::MutexGuard,
};

/// The file, inside the repository, that says "this is the repository of sysdeck" and holds
/// its id. An empty folder in the place of an unmounted disk does not have it.
pub(super) const MARKER: &str = "sysdeck-marker";
/// The file whose `flock` serializes the runs on the repository; it is made once and stays.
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

/// Writes the marker (`0600`, never over an existing one) and makes it durable, the file and the
/// folder that names it: a marker that a cut cable or a power cut loses leaves a repository that every
/// guard refuses for good (`MarkerMissing`), which the virtual machine of the integrity runs showed.
pub(super) fn write_marker(path: &RepoPath, id: &RepoId) -> Result<(), RepoError> {
    let mut marker = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file(path, MARKER))
        .map_err(errors::io)?;
    marker
        .write_all(id.as_str().as_bytes())
        .and_then(|()| marker.sync_all())
        .map_err(errors::io)?;
    File::open(path.as_path())
        .and_then(|folder| folder.sync_all())
        .map_err(errors::io)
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

/// Another writer's lock: `locks/` of restic and rustic holds a file per lock. `rustic_core`
/// 0.14.0 never makes it (`tests/rustic_library.rs` pins that), so this is for a repository
/// that restic or the program of rustic also writes to.
fn locked_by_another_tool(path: &RepoPath) -> bool {
    fs::read_dir(file(path, "locks")).is_ok_and(|mut d| d.next().is_some())
}

/// The first guard that fails, in the order of the record, or `None`.
pub(super) fn first_failure(
    path: &RepoPath,
    live: &RepoId,
    pin: &crate::retention::RepoPin,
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
    Ok(locked_by_another_tool(path).then_some(Skip::Locked))
}

/// How a run holds the repository.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Backups, checks and reads: any number at once, and none while a retention run holds it.
    Shared,
    /// A retention run: alone.
    Exclusive,
}

/// An advisory lock (`flock`) on `sysdeck-lock` in the repository, held until dropped. The kernel
/// releases it when the process ends **however it ends**, a `SIGKILL` included, so a killed run
/// leaves nothing to clean and no lock that nobody can take back.
pub(super) struct Hold {
    _file: File,
    _turn: MutexGuard<'static, ()>,
}

impl Hold {
    /// `None` if another run holds it in a way that excludes this one. Never waits for another
    /// process (it waits for the turn of this one, `heard.rs`). The lock
    /// file is made only inside a repository: in the empty folder that stands where a disk was
    /// not mounted, nothing is written.
    pub(super) fn take(path: &RepoPath, mode: Mode) -> Result<Option<Self>, RepoError> {
        let turn = heard::turn();
        let folder = fs::metadata(path.as_path()).map_err(|_| RepoError::Unavailable)?;
        if !folder.is_dir() || !file(path, "config").is_file() {
            return Err(RepoError::NotARepository);
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            // A link in the place of the lock file is not followed.
            .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
            .open(file(path, LOCK))
            .map_err(errors::io)?;
        let taken = match mode {
            Mode::Shared => file.try_lock_shared(),
            Mode::Exclusive => file.try_lock(),
        };
        match taken {
            Ok(()) => Ok(Some(Self {
                _file: file,
                _turn: turn,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(_)) => Err(RepoError::Io),
        }
    }
}

//! Changing a file that two programs write: `sysdeck-wm` (the size shortcut, the projector key)
//! and the Display panel both read the file of the monitors, change one entry and write it all,
//! so without a turn the second erases the first (`docs/design/toctou-audit.md`, finding 7).
//!
//! **The lock.** One `flock` on `.<file>.lock`, in the folder of the file and named from its
//! path, so both programs take the very same lock whatever the descriptor they hold. It is
//! taken only here, never while another lock of this crate is held (there is no other), and the
//! closure must not wait for anything. It goes when the descriptor is dropped, which is also
//! what happens on an error and when the closure panics. The wait is bounded.

use std::{
    fs::{self, DirBuilder, File},
    io::{self, Write},
    os::{fd::OwnedFd, unix::fs::DirBuilderExt},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    fs::{FlockOperation, Mode, OFlags, flock, open},
    io::Errno,
};

use crate::{Entry, files::read, render};

/// How long a change waits for the other program to end its own.
const WAIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(10);

/// Reads the file, lets `change` say what it becomes, and writes it, all while no other program
/// that changes it this way can do the same. A program that only reads is never held back, since
/// the file is replaced whole.
pub fn update(path: &Path, change: impl FnOnce(Vec<Entry>) -> Vec<Entry>) -> io::Result<()> {
    update_within(path, change, WAIT)
}

pub(crate) fn update_within(
    path: &Path,
    change: impl FnOnce(Vec<Entry>) -> Vec<Entry>,
    wait: Duration,
) -> io::Result<()> {
    let folder = make_folder(path)?;
    let _turn = Turn::take(&lock_of(path, &folder), wait)?;
    let entries = read(path)?;
    replace(path, render(&change(entries)).as_bytes())
}

/// Writes `bytes` as the whole file, through one of its own in the same folder, written to the
/// disk and then renamed over it, so nobody reads it halfway and a crash leaves one or the
/// other. For the user alone.
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = make_folder(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = folder.join(format!(".{name}.{}.tmp", std::process::id()));
    let done = write_whole(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if done.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    done?;
    File::open(&folder)?.sync_all()
}

fn write_whole(temporary: &Path, bytes: &[u8]) -> io::Result<()> {
    let flags = OFlags::WRONLY
        .union(OFlags::CREATE)
        .union(OFlags::TRUNC)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    let mut file = File::from(open(temporary, flags, Mode::from_raw_mode(0o600))?);
    file.write_all(bytes)?;
    file.sync_all()
}

fn make_folder(path: &Path) -> io::Result<PathBuf> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    Ok(folder.to_owned())
}

fn lock_of(path: &Path, folder: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    folder.join(format!(".{name}.lock"))
}

/// The lock, for as long as this lives.
pub(crate) struct Turn {
    _held: OwnedFd,
}

impl Turn {
    /// Opened read-only (a lock needs no more), so that taking it is not a change that the
    /// compositor's watch of the folder would wake for.
    pub(crate) fn take(lock: &Path, wait: Duration) -> io::Result<Self> {
        let flags = OFlags::RDONLY
            .union(OFlags::CREATE)
            .union(OFlags::NOFOLLOW)
            .union(OFlags::CLOEXEC);
        let held = open(lock, flags, Mode::from_raw_mode(0o600))?;
        let started = Instant::now();
        loop {
            match flock(&held, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(Self { _held: held }),
                Err(Errno::WOULDBLOCK) if started.elapsed() < wait => thread::sleep(POLL),
                Err(Errno::WOULDBLOCK) => return Err(busy(lock)),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

fn busy(lock: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!(
            "another program is changing the monitors ({}); try again",
            lock.display()
        ),
    )
}

#[cfg(test)]
mod tests;

//! The snapshots of backups that lost something and could not be forgotten at the time, kept in
//! the repository itself (`sysdeck-incomplete`, one id a line) so that maintenance, which is
//! another process and another day, knows which to remove.
//!
//! Adding and removing are each a read, a change and an atomic rewrite (a temporary file, synced,
//! renamed over, the folder synced), under a lock of their own that is held for that and nothing
//! else, so that an id noted while maintenance works is not lost. The file is bounded, and a line
//! that is not an id is `Corrupt`, never skipped: a list that cannot be trusted stops maintenance.

use super::guard::file;
use crate::{error::RepoError, id::SnapshotId, path::RepoPath};
use rustix::fs::OFlags;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    thread,
    time::Duration,
};

const LIST: &str = "sysdeck-incomplete";
const TEMPORARY: &str = "sysdeck-incomplete.tmp";
const LOCK: &str = "sysdeck-incomplete.lock";
/// More than this many pending is a repository that nobody maintains.
pub(crate) const MAX_NOTED: usize = 1_000;
const LINE: u64 = 65;
/// The whole of the lock is waited for this long: it is held for one small rewrite.
const WAIT: Duration = Duration::from_secs(5);
const TURN: Duration = Duration::from_millis(20);

fn open(path: &std::path::Path, truncate: bool) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(truncate)
        .mode(0o600)
        // A link in the place of one of these files is not followed.
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
}

fn locked(path: &RepoPath) -> Result<File, RepoError> {
    locked_for(path, WAIT)
}

fn locked_for(path: &RepoPath, wait: Duration) -> Result<File, RepoError> {
    let lock = open(&file(path, LOCK), false).map_err(|_| RepoError::Io)?;
    let mut waited = Duration::ZERO;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::WouldBlock) if waited < wait => {
                thread::sleep(TURN);
                waited += TURN;
            }
            Err(TryLockError::WouldBlock) => return Err(RepoError::Busy),
            Err(TryLockError::Error(_)) => return Err(RepoError::Io),
        }
    }
}

fn parse(text: &str) -> Result<Vec<SnapshotId>, RepoError> {
    let ids = text
        .lines()
        .map(SnapshotId::new)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| RepoError::Corrupt)?;
    if ids.len() > MAX_NOTED {
        return Err(RepoError::Corrupt);
    }
    Ok(ids)
}

fn read_list(path: &RepoPath) -> Result<Vec<SnapshotId>, RepoError> {
    let mut text = String::new();
    match File::open(file(path, LIST)) {
        Ok(found) => {
            found
                .take(LINE * MAX_NOTED as u64 + 1)
                .read_to_string(&mut text)
                .map_err(|_| RepoError::Corrupt)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(RepoError::Io),
    }
    parse(&text)
}

/// The pending ids, in the order they were noted.
pub(super) fn read(path: &RepoPath) -> Result<Vec<SnapshotId>, RepoError> {
    let _lock = locked(path)?;
    read_list(path)
}

fn write_list(path: &RepoPath, ids: &[SnapshotId]) -> Result<(), RepoError> {
    let (list, temporary) = (file(path, LIST), file(path, TEMPORARY));
    if ids.is_empty() {
        return match fs::remove_file(&list) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(RepoError::Io),
            _ => Ok(()),
        };
    }
    let text: String = ids.iter().map(|id| format!("{id}\n")).collect();
    let mut staged = open(&temporary, true).map_err(|_| RepoError::Io)?;
    staged
        .write_all(text.as_bytes())
        .and_then(|()| staged.sync_all())
        .map_err(|_| RepoError::Io)?;
    fs::rename(&temporary, &list).map_err(|_| RepoError::Io)?;
    File::open(path.as_path())
        .and_then(|folder| folder.sync_all())
        .map_err(|_| RepoError::Io)
}

/// Adds an id (once).
pub(super) fn note(path: &RepoPath, id: &SnapshotId) -> Result<(), RepoError> {
    let _lock = locked(path)?;
    let mut ids = read_list(path)?;
    if ids.contains(id) {
        return Ok(());
    }
    if ids.len() >= MAX_NOTED {
        return Err(RepoError::TooMany);
    }
    ids.push(id.clone());
    write_list(path, &ids)
}

/// Takes these ids off the list, and only these: what was noted meanwhile stays.
pub(super) fn settle(path: &RepoPath, done: &[SnapshotId]) -> Result<(), RepoError> {
    let _lock = locked(path)?;
    let kept: Vec<_> = read_list(path)?
        .into_iter()
        .filter(|id| !done.contains(id))
        .collect();
    write_list(path, &kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use sysdeck_testutil::TempDir;

    fn repo(dir: &TempDir) -> RepoPath {
        RepoPath::new(dir.path().to_str().unwrap()).unwrap()
    }

    fn id(n: u8) -> SnapshotId {
        SnapshotId::new(&format!("{n:064x}")).unwrap()
    }

    #[test]
    fn the_lock_is_waited_for_a_while_and_then_it_is_busy() {
        let dir = TempDir::new("noted-lock");
        let path = repo(&dir);
        let holder = open(&file(&path, LOCK), false).unwrap();
        holder.lock().unwrap();
        let started = std::time::Instant::now();
        let busy = locked_for(&path, Duration::from_millis(200));
        assert_eq!(busy.err(), Some(RepoError::Busy));
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(200), "it waited: {took:?}");
        assert!(took < Duration::from_secs(3), "and not for ever: {took:?}");
        // Told not to wait, it does not: a contended lock is busy before a turn could have passed.
        let started = std::time::Instant::now();
        assert_eq!(
            locked_for(&path, Duration::ZERO).err(),
            Some(RepoError::Busy)
        );
        assert!(
            started.elapsed() < TURN,
            "it slept: {:?}",
            started.elapsed()
        );
        drop(holder);
        assert!(
            locked_for(&path, Duration::ZERO).is_ok(),
            "free, it is taken at once"
        );
    }

    #[test]
    fn a_lock_that_is_let_go_while_waiting_is_taken() {
        let dir = TempDir::new("noted-lock-let-go");
        let path = repo(&dir);
        let holder = open(&file(&path, LOCK), false).unwrap();
        holder.lock().unwrap();
        let letting = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(holder);
        });
        assert!(locked_for(&path, Duration::from_secs(5)).is_ok());
        letting.join().unwrap();
    }

    #[test]
    fn a_list_that_cannot_be_read_is_an_error_and_not_an_empty_list() {
        let dir = TempDir::new("noted-unreadable");
        let path = repo(&dir);
        note(&path, &id(1)).unwrap();
        let list = dir.path().join(LIST);
        fs::set_permissions(&list, fs::Permissions::from_mode(0o000)).unwrap();
        if File::open(&list).is_ok() {
            return; // root reads everything
        }
        assert_eq!(read(&path), Err(RepoError::Io));
        assert_eq!(note(&path, &id(2)), Err(RepoError::Io));
        fs::set_permissions(&list, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read(&path).unwrap(), [id(1)]);
    }

    #[test]
    fn a_list_that_cannot_be_removed_is_an_error_and_stays() {
        let dir = TempDir::new("noted-stays");
        let path = repo(&dir);
        note(&path, &id(1)).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let writable = fs::File::create(dir.path().join("probe")).is_ok();
        let result = settle(&path, &[id(1)]);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        if writable {
            return; // root writes anywhere
        }
        assert_eq!(result, Err(RepoError::Io));
        assert_eq!(read(&path).unwrap(), [id(1)], "the entry is still there");
    }

    #[test]
    fn noting_twice_writes_once_and_settling_takes_only_what_it_is_told() {
        let dir = TempDir::new("noted-once");
        let path = repo(&dir);
        note(&path, &id(1)).unwrap();
        note(&path, &id(2)).unwrap();
        note(&path, &id(1)).unwrap();
        assert_eq!(read(&path).unwrap(), [id(1), id(2)]);
        settle(&path, &[id(1), id(9)]).unwrap();
        assert_eq!(read(&path).unwrap(), [id(2)]);
        settle(&path, &[id(2)]).unwrap();
        assert!(!dir.path().join(LIST).exists());
        settle(&path, &[id(2)]).unwrap();
    }
}

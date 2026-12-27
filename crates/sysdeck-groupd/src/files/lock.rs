//! The lock on a group file while it is changed. `/etc/group` can be opened by everyone, and
//! whoever has a file open can lock it: so the service never waits for the lock without an end.

use std::{
    fs::File,
    io, thread,
    time::{Duration, Instant},
};

use rustix::{
    fs::{FlockOperation, flock},
    io::Errno,
};

/// How long a change waits for whoever holds the lock, and how often it looks.
const WAIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(10);

/// Locks `file` if `wanted`, as a change does; a check only reads and takes no lock.
pub(super) fn take_if(wanted: bool, file: &File) -> io::Result<()> {
    if wanted {
        take_within(file, WAIT)
    } else {
        Ok(())
    }
}

/// Takes the lock, waiting at most `wait` for whoever holds it. One that is still held then is
/// an error (`WouldBlock`), and the change is not made.
fn take_within(file: &File, wait: Duration) -> io::Result<()> {
    let started = Instant::now();
    loop {
        match flock(file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => return Ok(()),
            Err(Errno::WOULDBLOCK) if started.elapsed() < wait => thread::sleep(POLL),
            Err(Errno::WOULDBLOCK) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "another program holds the lock of the group files",
                ));
            }
            Err(other) => return Err(other.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::TempDir;

    use super::*;

    fn opened(dir: &TempDir) -> File {
        let path = dir.path().join("group");
        if !path.exists() {
            std::fs::write(&path, "root:x:0:\n").unwrap();
        }
        File::open(path).unwrap()
    }

    #[test]
    fn a_lock_that_another_holds_is_given_up_on_and_said() {
        let dir = TempDir::new("groupd-lock");
        let theirs = opened(&dir);
        flock(&theirs, FlockOperation::LockExclusive).unwrap();
        let ours = opened(&dir);
        let started = Instant::now();

        let error = take_within(&ours, Duration::from_millis(80)).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(80), "{waited:?}");
        assert!(waited < Duration::from_secs(2), "{waited:?}");
    }

    #[test]
    fn a_lock_that_is_let_go_while_waiting_is_taken() {
        let dir = TempDir::new("groupd-lock");
        let theirs = opened(&dir);
        flock(&theirs, FlockOperation::LockExclusive).unwrap();
        let ours = opened(&dir);
        let holder = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            drop(theirs);
        });
        take_within(&ours, Duration::from_secs(5)).unwrap();
        holder.join().unwrap();
    }

    #[test]
    fn a_free_lock_is_taken_at_once_and_a_check_takes_none() {
        let dir = TempDir::new("groupd-lock");
        let ours = opened(&dir);
        take_if(true, &ours).unwrap();
        // Held now: another descriptor cannot have it, but a check does not ask for it.
        let other = opened(&dir);
        assert!(take_within(&other, Duration::ZERO).is_err());
        take_if(false, &other).unwrap();
    }
}

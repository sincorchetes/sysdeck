//! A turn between the programs that read a file, change it and write it all: one `flock` on a
//! file of its own, taken before the reading and given up when the value is dropped, whatever
//! the way out (an error and a panic included). It holds back only the writers that take it; one
//! that does not is met by comparing what was read with the file right before the rename.
//!
//! The lock is a descriptor opened read-only, so taking it is not a change that a watch of the
//! folder would wake for, and the wait is bounded.

use std::{
    io,
    os::fd::OwnedFd,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use rustix::{
    fs::{FlockOperation, Mode, OFlags, flock, open},
    io::Errno,
};

/// How long a writer waits for another one to end, and how often it looks.
pub const WAIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(10);

/// The lock, for as long as this lives.
pub struct Turn {
    _held: OwnedFd,
}

impl Turn {
    /// Waits at most [`WAIT`]. The file is made if it is not there, for the user alone, and a
    /// link is never followed.
    pub fn take(lock: &Path) -> io::Result<Self> {
        Self::take_for(lock, WAIT)
    }

    pub fn take_for(lock: &Path, wait: Duration) -> io::Result<Self> {
        let flags = OFlags::CREATE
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
            "another program is changing the same file ({}); try again",
            lock.display()
        ),
    )
}

#[cfg(test)]
mod tests;

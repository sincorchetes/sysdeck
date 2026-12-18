//! What a vault file was when it was read, and the lock that keeps its writers one after the
//! other. Together they are how a write finds out that somebody else wrote since (see
//! `docs/design/toctou-audit.md`, finding 5): the clock is not asked, only the file.

use std::{
    fs::{File, Metadata, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

use std::time::{Duration, Instant};

use rustix::fs::{FlockOperation, OFlags, flock};
use sha2::{Digest, Sha256};

/// How long a write waits for another one to end, and how often it looks.
const WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);

/// Which file it was and what it held: the device and the inode say it is the same file, the
/// digest of the whole content says it was not written in place (a clock that is too coarse
/// could not).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    device: u64,
    inode: u64,
    digest: [u8; 32],
}

impl Stamp {
    pub(super) fn of(bytes: &[u8], meta: &Metadata) -> Self {
        Self {
            device: meta.dev(),
            inode: meta.ino(),
            digest: Sha256::digest(bytes).into(),
        }
    }
}

/// Never follows a link, and never waits for the other end of a pipe.
pub(super) fn guarded() -> OpenOptions {
    let mut options = OpenOptions::new();
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    options.custom_flags(flags.bits().cast_signed());
    options
}

/// The writers of one vault, one after the other, for as long as this lives. Only the programs
/// that take it are held back; the others are met by the comparison of the [`Stamp`].
pub(super) struct Turn {
    /// The lock goes when the file is closed, whatever the way out (an error included).
    _held: File,
}

impl Turn {
    pub(super) fn take(lock: &Path) -> io::Result<Self> {
        Self::take_for(lock, WAIT)
    }

    pub(super) fn take_for(lock: &Path, wait: Duration) -> io::Result<Self> {
        let file = guarded()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(lock)?;
        let started = Instant::now();
        loop {
            match flock(&file, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Ok(Self { _held: file }),
                Err(rustix::io::Errno::WOULDBLOCK) if started.elapsed() < wait => {
                    std::thread::sleep(POLL);
                }
                Err(error) => return Err(io::Error::from(error)),
            }
        }
    }
}

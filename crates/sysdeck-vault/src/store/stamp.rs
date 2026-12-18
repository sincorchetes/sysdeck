//! What a vault file was when it was read. With the turn between its writers (`sysdeck-turn`) it
//! is how a write finds out that somebody else wrote since (see `docs/design/toctou-audit.md`,
//! finding 5): the clock is not asked, only the file.

use std::{
    fs::{Metadata, OpenOptions},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};

use rustix::fs::OFlags;
use sha2::{Digest, Sha256};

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

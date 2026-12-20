//! What the client needs of a connection beyond reading and writing: to say "that is the whole of
//! the request" (the server reads until the end, which is how it knows nothing more is coming),
//! and to give up after a time.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use crate::server::Class;

pub trait Duplex: Read + Write {
    /// No more will be written; what is read still can be.
    fn finish_writing(&mut self) -> io::Result<()>;
    /// A read or a write that waits longer than this fails.
    fn limit_time(&mut self, wait: Duration) -> io::Result<()>;
}

impl Duplex for UnixStream {
    fn finish_writing(&mut self) -> io::Result<()> {
        self.shutdown(std::net::Shutdown::Write)
    }

    fn limit_time(&mut self, wait: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(wait))?;
        self.set_write_timeout(Some(wait))
    }
}

/// How the client reaches a class: a new connection for each call.
pub trait Connect {
    type Stream: Duplex;
    fn open(&mut self, class: Class) -> io::Result<Self::Stream>;
}

/// The sockets of the classes: the two of LVM, and, if they are given, the two of ZFS and the two of
/// Btrfs.
pub struct UnixConnect {
    snapshot: PathBuf,
    mount: PathBuf,
    zfs: Option<(PathBuf, PathBuf)>,
    btrfs: Option<(PathBuf, PathBuf)>,
}

impl UnixConnect {
    pub fn new(snapshot: impl Into<PathBuf>, mount: impl Into<PathBuf>) -> Self {
        Self {
            snapshot: snapshot.into(),
            mount: mount.into(),
            zfs: None,
            btrfs: None,
        }
    }

    /// The sockets of the classes of ZFS.
    #[must_use]
    pub fn with_zfs(mut self, snapshot: impl Into<PathBuf>, mount: impl Into<PathBuf>) -> Self {
        self.zfs = Some((snapshot.into(), mount.into()));
        self
    }

    /// The sockets of the classes of Btrfs.
    #[must_use]
    pub fn with_btrfs(mut self, snapshot: impl Into<PathBuf>, mount: impl Into<PathBuf>) -> Self {
        self.btrfs = Some((snapshot.into(), mount.into()));
        self
    }
}

impl Connect for UnixConnect {
    type Stream = UnixStream;

    fn open(&mut self, class: Class) -> io::Result<UnixStream> {
        let missing = |what: &'static str| io::Error::new(io::ErrorKind::NotFound, what);
        let path = match (class, &self.zfs, &self.btrfs) {
            (Class::Snapshot, ..) => &self.snapshot,
            (Class::Mount, ..) => &self.mount,
            (Class::ZfsSnapshot, Some((snapshot, _)), _) => snapshot,
            (Class::ZfsMount, Some((_, mount)), _) => mount,
            (Class::BtrfsSnapshot, _, Some((snapshot, _))) => snapshot,
            (Class::BtrfsMount, _, Some((_, mount))) => mount,
            (Class::ZfsSnapshot | Class::ZfsMount, None, _) => {
                return Err(missing("the sockets of ZFS are not given"));
            }
            (Class::BtrfsSnapshot | Class::BtrfsMount, _, None) => {
                return Err(missing("the sockets of Btrfs are not given"));
            }
        };
        UnixStream::connect(path)
    }
}

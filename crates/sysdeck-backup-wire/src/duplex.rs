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

/// The sockets of the two classes.
pub struct UnixConnect {
    snapshot: PathBuf,
    mount: PathBuf,
}

impl UnixConnect {
    pub fn new(snapshot: impl Into<PathBuf>, mount: impl Into<PathBuf>) -> Self {
        Self {
            snapshot: snapshot.into(),
            mount: mount.into(),
        }
    }
}

impl Connect for UnixConnect {
    type Stream = UnixStream;

    fn open(&mut self, class: Class) -> io::Result<UnixStream> {
        let path = match class {
            Class::Snapshot => &self.snapshot,
            Class::Mount => &self.mount,
        };
        UnixStream::connect(path)
    }
}

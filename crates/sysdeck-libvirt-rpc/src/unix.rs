//! The socket of the daemon: who owns the other end is checked before a byte is sent, and the
//! whole of every call has a time budget, so a daemon that is stuck or that drips bytes cannot
//! hold the thread.

use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    time::{Duration, Instant},
};

use rustix::net::sockopt::socket_peercred;

use crate::{
    client_error::ClientError,
    connection::{Channel, Connection, Mode},
    protocol::{SYSTEM_SOCKET, SYSTEM_SOCKET_READ_ONLY, SYSTEM_URI},
};

/// How long a call has to finish.
pub const DEFAULT_BUDGET: Duration = Duration::from_secs(10);

/// A socket whose reads and writes stop when the budget of the call is spent.
pub struct Timed {
    stream: UnixStream,
    until: Instant,
}

impl Timed {
    /// The socket itself, for what takes the connection over (the stream of a console), which
    /// sets its own timeouts.
    pub fn into_stream(self) -> UnixStream {
        self.stream
    }

    fn arm(&self) -> io::Result<()> {
        let left = self
            .until
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or(io::ErrorKind::TimedOut)?;
        self.stream.set_read_timeout(Some(left))?;
        self.stream.set_write_timeout(Some(left))
    }
}

fn timed_out(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::WouldBlock => io::ErrorKind::TimedOut.into(),
        _ => error,
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.arm()?;
        self.stream.read(buf).map_err(timed_out)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.arm()?;
        self.stream.write(buf).map_err(timed_out)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

impl Channel for Timed {
    fn begin(&mut self, total: Duration) -> io::Result<()> {
        self.until = Instant::now() + total;
        Ok(())
    }
}

/// `qemu:///system`, on the socket of the daemon, which must belong to root.
pub fn connect_system(mode: Mode) -> Result<Connection<Timed>, ClientError> {
    connect_at(system_socket(mode), ROOT, SYSTEM_URI, mode, DEFAULT_BUDGET)
}

/// The socket of the daemon for each mode: the read-only one cannot change anything.
pub fn system_socket(mode: Mode) -> &'static Path {
    Path::new(match mode {
        Mode::ReadWrite => SYSTEM_SOCKET,
        Mode::ReadOnly => SYSTEM_SOCKET_READ_ONLY,
    })
}

const ROOT: u32 = 0;

/// Connects to the socket at `path` and opens `uri`. The user at the other end must be
/// `expected_uid`: the check cannot be left out, and only a test names another user.
pub fn connect_at(
    path: &Path,
    expected_uid: u32,
    uri: &str,
    mode: Mode,
    budget: Duration,
) -> Result<Connection<Timed>, ClientError> {
    let stream = UnixStream::connect(path)?;
    let found = socket_peercred(&stream)
        .map_err(io::Error::from)?
        .uid
        .as_raw();
    if found != expected_uid {
        return Err(ClientError::WrongPeer {
            expected: expected_uid,
            found,
        });
    }
    // Every call begins with its own budget; until then there is no time to spend.
    let channel = Timed {
        stream,
        until: Instant::now(),
    };
    let mut connection = Connection::new(channel, budget);
    connection.open(uri, mode)?;
    Ok(connection)
}

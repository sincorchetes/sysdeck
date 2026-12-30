//! The socket of the daemon: who owns the other end is checked before a byte is sent, and the
//! whole of every call has a time budget, so a daemon that is stuck or that drips bytes cannot
//! hold the thread.

use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    time::{Duration, Instant},
};

use rustix::{
    io::Errno,
    net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, sockopt::socket_peercred},
};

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
    let stream = connect_within(path, budget)?;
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

/// How long to wait before trying again a socket whose queue was full.
const RETRY: Duration = Duration::from_millis(50);

/// Connects to `path` within `budget`. A connect to a unix socket whose queue of waiting
/// clients is full blocks until there is room, and any local user can fill it when the socket
/// is open to all (finding A-61 of the audit of 2026-12-29); so the socket does not wait, and
/// a full queue is tried again until the budget is spent.
pub(crate) fn connect_within(path: &Path, budget: Duration) -> io::Result<UnixStream> {
    let address = SocketAddrUnix::new(path)?;
    let until = Instant::now() + budget;
    let flags = SocketFlags::NONBLOCK | SocketFlags::CLOEXEC;
    let socket = rustix::net::socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
    loop {
        match rustix::net::connect(&socket, &address) {
            Ok(()) => break,
            Err(Errno::AGAIN) if room_for_a_retry(Instant::now(), until) => {
                std::thread::sleep(RETRY)
            }
            Err(Errno::AGAIN) => return Err(io::ErrorKind::TimedOut.into()),
            Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let stream = UnixStream::from(socket);
    stream.set_nonblocking(false)?;
    Ok(stream)
}

/// Whether another wait still ends before the budget does: a wait that would end at the very
/// end of the budget, or after it, is not begun.
fn room_for_a_retry(now: Instant, until: Instant) -> bool {
    now + RETRY < until
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;

    use super::*;

    #[test]
    fn a_socket_whose_queue_is_full_is_given_up_on_within_the_budget() {
        let folder = sysdeck_testutil::TempDir::new("libvirt-queue");
        let path = folder.path().join("full.sock");
        let _listener = UnixListener::bind(&path).unwrap();
        // Nobody accepts: the queue fills, as with clients that hold it.
        let mut held = Vec::new();
        while let Ok(stream) = connect_within(&path, Duration::ZERO) {
            held.push(stream);
            assert!(held.len() < 100_000, "the queue never filled");
        }
        let start = Instant::now();
        let refused = connect_within(&path, Duration::from_millis(300)).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::TimedOut);
        let waited = start.elapsed();
        assert!(waited >= Duration::from_millis(200), "{waited:?}");
        assert!(waited < Duration::from_secs(3), "{waited:?}");
    }

    #[test]
    fn a_wait_is_begun_only_when_it_ends_inside_the_budget() {
        let now = Instant::now();
        let tick = Duration::from_nanos(1);
        assert!(room_for_a_retry(now, now + RETRY + tick));
        assert!(!room_for_a_retry(now, now + RETRY));
        assert!(!room_for_a_retry(now, now + RETRY - tick));
        assert!(!room_for_a_retry(now, now));
    }

    #[test]
    fn a_socket_that_takes_clients_is_connected_to_and_blocks_as_before() {
        let folder = sysdeck_testutil::TempDir::new("libvirt-open");
        let path = folder.path().join("open.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let stream = connect_within(&path, DEFAULT_BUDGET).unwrap();
        let _accepted = listener.accept().unwrap();
        let mut buffer = [0_u8; 1];
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        // Blocking again: a read waits for the timeout instead of failing at once.
        let error = (&stream).read(&mut buffer).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        assert!(connect_within(&folder.path().join("none.sock"), DEFAULT_BUDGET).is_err());
    }
}

//! The connection that systemd accepted (`Accept=yes` with `StandardInput=socket`) is the standard input
//! of the process. It is **copied** with `dup` (a descriptor that the process has, and not a number that
//! it trusts to be there), and it must be a stream socket of the unix family: anything else is not a
//! connection. No `unsafe`, no `/proc` (a socket cannot be opened through it) and no `LISTEN_FDS`.

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

use rustix::io::fcntl_dupfd_cloexec;
use rustix::net::{AddressFamily, SocketType, getsockname, sockopt::socket_type};
use rustix::stdio::stdin;

/// The descriptor is not a connection of ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAConnection;

/// The connection on the standard input.
pub fn connection_on_stdin() -> Result<UnixStream, NotAConnection> {
    // Above the three of the standard streams, and closed on exec.
    let fd = fcntl_dupfd_cloexec(stdin(), 3).map_err(|_| NotAConnection)?;
    connection_from(fd)
}

/// `fd` as a connection, if it is a stream socket of the unix family.
pub fn connection_from(fd: OwnedFd) -> Result<UnixStream, NotAConnection> {
    let stream = socket_type(&fd).is_ok_and(|kind| kind == SocketType::STREAM);
    let unix = getsockname(&fd).is_ok_and(|name| name.address_family() == AddressFamily::UNIX);
    if stream && unix {
        Ok(UnixStream::from(fd))
    } else {
        Err(NotAConnection)
    }
}

#[cfg(test)]
mod tests;

//! The real connection: a unix socket that is accepted already (by systemd, with `Accept=yes`), read one
//! byte at a time so that **nothing past the end of the line is ever taken**, and never waited for
//! longer than the time the caller says.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, fstat, openat, statat};
use rustix::io::{Errno, read};
use rustix::net::{SendFlags, send, sockopt::socket_peercred};

use crate::wire::{Line, Wire, WireError};
use sysdeck_backup_guest::MAX_LINE;

pub struct SocketWire {
    stream: UnixStream,
}

impl SocketWire {
    /// Takes the connection and makes it so that no call waits on its own.
    pub fn new(stream: UnixStream) -> std::io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self { stream })
    }

    /// `true` when the socket is ready for `flags` before `until`; `false` when the time ran out.
    fn wait(&self, flags: PollFlags, until: Instant) -> Result<bool, WireError> {
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let timeout = rustix::event::Timespec {
                tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
                tv_nsec: i64::from(left.subsec_nanos()),
            };
            let mut fds = [PollFd::new(&self.stream, flags)];
            match poll(&mut fds, Some(&timeout)) {
                Ok(0) => return Ok(false),
                Ok(_) => return Ok(true),
                Err(Errno::INTR) => {}
                Err(_) => return Err(WireError::Io),
            }
        }
    }
}

/// The moment `within_ms` from now. One that the clock cannot count is now: the wait is over.
fn deadline(within_ms: u64) -> Instant {
    let now = Instant::now();
    now.checked_add(Duration::from_millis(within_ms))
        .unwrap_or(now)
}

impl Wire for SocketWire {
    fn peer_uid(&self) -> Option<u32> {
        socket_peercred(&self.stream)
            .ok()
            .map(|credentials| credentials.uid.as_raw())
    }

    fn read_line(&mut self, within_ms: u64) -> Result<Line, WireError> {
        let until = deadline(within_ms);
        let mut text = Vec::with_capacity(MAX_LINE);
        loop {
            if !self.wait(PollFlags::IN, until)? {
                return Err(WireError::Timeout);
            }
            let mut one = [0u8; 1];
            match read(&self.stream, &mut one) {
                Ok(0) => return Ok(Line::Eof),
                Ok(_) => {}
                Err(Errno::AGAIN | Errno::INTR) => continue,
                Err(_) => return Err(WireError::Io),
            }
            let [byte] = one;
            if byte == b'\n' {
                return String::from_utf8(text)
                    .map(Line::Text)
                    .map_err(|_| WireError::NotText);
            }
            if text.len() == MAX_LINE {
                return Err(WireError::TooLong);
            }
            text.push(byte);
        }
    }

    fn pending(&mut self) -> bool {
        self.wait(PollFlags::IN, Instant::now()).unwrap_or(false)
    }

    fn write_line(&mut self, text: &str, within_ms: u64) -> Result<(), WireError> {
        let until = deadline(within_ms);
        let bytes = format!("{text}\n").into_bytes();
        let mut rest: &[u8] = &bytes;
        while !rest.is_empty() {
            if !self.wait(PollFlags::OUT, until)? {
                return Err(WireError::Timeout);
            }
            match send(&self.stream, rest, SendFlags::NOSIGNAL) {
                Ok(sent) => rest = rest.get(sent..).unwrap_or_default(),
                Err(Errno::AGAIN | Errno::INTR) => {}
                Err(_) => return Err(WireError::Io),
            }
        }
        Ok(())
    }
}

/// Why the owner of a socket could not be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerError {
    /// Not a socket (a link to one, a file, anything else), or a path with no folder and name.
    NotASocket,
    /// The folder of the socket is not one that only the trusted user can change: somebody else could
    /// put another socket in its place.
    UntrustedFolder,
    Io(i32),
}

/// The user that owns the **socket of the unit** (what systemd made, with `SocketUser=`): the only
/// user that may talk to it. It is read from the path, not from the connection that was accepted: the
/// inode of an accepted socket is anonymous and belongs to whoever runs the server.
///
/// The folder is opened first, without following a link, and **must belong to `folder_owner` (root, in
/// the unit) and have no write for the group or others** (the sticky bit does not make up for it); the
/// socket is then looked at **relative to that descriptor** and a link is not followed, so the path is
/// not resolved twice and nothing can be swapped in between.
pub fn socket_owner(path: &Path, folder_owner: u32) -> Result<u32, OwnerError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let (Some(parent), Some(name)) = (parent, path.file_name()) else {
        return Err(OwnerError::NotASocket);
    };
    let flags = OFlags::PATH
        .union(OFlags::DIRECTORY)
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);
    let folder = openat(CWD, parent, flags, Mode::empty()).map_err(io_error)?;
    let folder_stat = fstat(&folder).map_err(io_error)?;
    if folder_stat.st_uid != folder_owner || folder_stat.st_mode & 0o022 != 0 {
        return Err(OwnerError::UntrustedFolder);
    }
    let stat = statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io_error)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Socket {
        return Err(OwnerError::NotASocket);
    }
    Ok(stat.st_uid)
}

fn io_error(errno: Errno) -> OwnerError {
    OwnerError::Io(errno.raw_os_error())
}

#[cfg(test)]
mod tests;

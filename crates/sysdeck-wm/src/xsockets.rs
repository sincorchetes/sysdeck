//! The sockets of an X display, held by the compositor so that X programs can connect before
//! `xwayland-satellite` runs: it is started when the first one does, and given these sockets.

mod safety;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{SocketAddr, UnixListener};
use std::path::Path;
use std::process;

use rustix::io::{FdFlags, fcntl_setfd};

use safety::{Lock, ensure_directory, read_lock};

const DIRECTORY: &str = "/tmp/.X11-unix";

/// The files a display has in `/tmp`: its socket and its lock.
fn paths(number: u32) -> [String; 2] {
    [
        format!("{DIRECTORY}/X{number}"),
        format!("/tmp/.X{number}-lock"),
    ]
}

/// The user this process acts as: whose the locks and the sockets are.
fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// Whether nothing uses the display. What a program that is gone left is cleaned away: the
/// lock holds the number of the process that made it. A lock that is not the user's own (a link,
/// the file of somebody else) is not ours to read or to take over: the display is not free.
pub fn is_free(number: u32) -> bool {
    let [socket, lock] = paths(number);
    let nothing_there = |path: &str| fs::symlink_metadata(path).is_err();
    match read_lock(Path::new(&lock), me()) {
        Lock::Held(pid) if !Path::new(&format!("/proc/{pid}")).exists() => {
            let _ = fs::remove_file(&socket);
            let _ = fs::remove_file(&lock);
            true
        }
        Lock::Held(_) | Lock::Foreign => false,
        Lock::Garbled | Lock::Missing => nothing_there(&socket) && nothing_there(&lock),
    }
}

/// The files of a display while it is ours: they go when it does.
struct Files(u32);

impl Drop for Files {
    fn drop(&mut self) {
        for path in paths(self.0) {
            let _ = fs::remove_file(path);
        }
    }
}

pub struct XSockets {
    listeners: [UnixListener; 2],
    _files: Files,
}

impl XSockets {
    /// Makes the lock and listens on the socket of the file system and on the abstract one, as
    /// X servers do and X programs try in that order. The folder of the sockets is looked at first:
    /// one that is not as X programs expect (a link, another user's, open to all without the sticky
    /// bit) is an error and no socket is made in it.
    pub fn bind(number: u32) -> io::Result<Self> {
        let [socket, lock] = paths(number);
        ensure_directory(Path::new(DIRECTORY), me())?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o444)
            .open(&lock)?;
        // From here on whatever fails takes the files with it.
        let files = Files(number);
        writeln!(file, "{:>10}", process::id())?;
        let on_disk = UnixListener::bind(&socket)?;
        // Only the user may connect: what `bind` gives depends on the umask of the process.
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        let name = SocketAddr::from_abstract_name(socket.as_bytes())?;
        let abstract_one = UnixListener::bind_addr(&name)?;
        Ok(Self {
            listeners: [on_disk, abstract_one],
            _files: files,
        })
    }

    pub fn listeners(&self) -> &[UnixListener; 2] {
        &self.listeners
    }

    /// Runs `start` with the sockets open to the program it starts: they are closed on exec
    /// for everything else, and only while it starts are they not.
    pub fn lent<T>(&self, start: impl FnOnce(&[RawFd]) -> T) -> io::Result<T> {
        for listener in &self.listeners {
            fcntl_setfd(listener.as_fd(), FdFlags::empty())?;
        }
        let descriptors = self.listeners.each_ref().map(AsRawFd::as_raw_fd);
        let started = start(&descriptors);
        for listener in &self.listeners {
            fcntl_setfd(listener.as_fd(), FdFlags::CLOEXEC)?;
        }
        Ok(started)
    }
}

#[cfg(test)]
mod tests;

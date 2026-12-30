//! The client of the kiosk: the greeter, started with the one end of a socket that the kiosk keeps the other
//! end of (`WAYLAND_SOCKET`), and with nothing else of the kiosk's.
//!
//! The client gets no card, no seat and no device of input: every descriptor of the kiosk is closed on
//! `exec`, and `leaks` says which one is not, so that the loop refuses to start the client over it.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, ExitStatus, Stdio};

use rustix::io::{FdFlags, fcntl_setfd};

/// `O_CLOEXEC`, as the `flags` of `/proc/self/fdinfo/N` write it (in octal).
const CLOEXEC: u32 = 0o2_000_000;

/// The program, and what the kiosk waits for from it.
pub struct Client {
    child: Child,
}

/// Starts `program` with its Wayland socket. The other end is the server's.
pub fn spawn(program: &OsStr, args: &[OsString]) -> io::Result<(Client, UnixStream)> {
    let (ours, theirs) = UnixStream::pair()?;
    // Only this end is for the client: it is the one descriptor that is kept across the `exec`.
    fcntl_setfd(&theirs, FdFlags::empty()).map_err(io::Error::from)?;
    let child = Command::new(program)
        .args(args)
        .env("WAYLAND_SOCKET", theirs.as_raw_fd().to_string())
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .spawn()?;
    // The client has its own copy now; ours would keep the socket open after it left.
    drop(theirs);
    Ok((Client { child }, ours))
}

impl Client {
    /// How it ended, if it has: without waiting.
    pub fn exited(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Ends it if it is still there, and takes its end: it is not left as a process with no parent.
    pub fn stop(mut self) -> io::Result<ExitStatus> {
        if self.child.try_wait()?.is_none() {
            // It may have gone between the look and the kill: that is not a failure.
            let _ = self.child.kill();
        }
        self.child.wait()
    }
}

/// A client that is let go without `stop`, as when the loop ends with an error, is ended and taken
/// all the same: a window of the greeter must not outlive the kiosk that shows it. Once `stop` took
/// its end this does nothing.
impl Drop for Client {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The descriptors of this process (but the three of the console) that would be inherited by a program it
/// starts. The kiosk has none, and what it starts is not to be given one.
pub fn leaks() -> io::Result<Vec<u32>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc/self/fd")? {
        let name = entry?.file_name();
        let Some(number) = name.to_str().and_then(|text| text.parse::<u32>().ok()) else {
            continue;
        };
        if number <= 2 {
            continue;
        }
        // The descriptor of the listing itself is gone by now: it is not one that is kept.
        let Ok(info) = std::fs::read_to_string(format!("/proc/self/fdinfo/{number}")) else {
            continue;
        };
        if flags(&info).is_some_and(|flags| flags & CLOEXEC == 0) {
            found.push(number);
        }
    }
    found.sort_unstable();
    Ok(found)
}

/// The `flags` that `/proc/self/fdinfo/N` says the descriptor was opened with.
fn flags(info: &str) -> Option<u32> {
    let line = info.lines().find_map(|line| line.strip_prefix("flags:"))?;
    u32::from_str_radix(line.trim(), 8).ok()
}

#[cfg(test)]
mod tests;

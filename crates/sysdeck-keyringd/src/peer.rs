//! Which program is on the other end of a connection of the bus: found out by the daemon of the
//! bus and, for the file, by the probe, never by what the program says of itself. A program is its
//! executable and what that file holds, so a binary that was replaced is another program.
//!
//! The service is confined with Landlock, and a confined process cannot read `/proc/<pid>/exe` of
//! any process outside its domain. So the file is read, hashed and named by a probe that was
//! started before the confinement (`sysdeck-owners`), and that is bounded in size and in time.

use std::{
    os::fd::{AsFd, OwnedFd},
    sync::Arc,
};

use futures_util::future::BoxFuture;
use sysdeck_owners::{Probe, Unidentified, process_of};
use zbus::Connection;

pub use sysdeck_owners::programs::{MOST_EXECUTABLE, MOST_PATH};

/// A program: where its file is, and the SHA-256 of what the file holds, in hexadecimal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Program {
    pub exe: String,
    pub hash: String,
}

/// Why a program could not be told. Every one of them is a no.
#[derive(Debug, PartialEq, Eq)]
pub enum Unknown {
    /// The process is gone, the bus does not know the connection, or the probe is not there.
    Gone,
    /// Its executable cannot be read, has no path that can be kept, or is too big to hash.
    Unreadable,
}

/// Whoever can say which program a connection is.
pub trait Peers: Send + Sync {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>>;
}

/// The daemon of the session bus, and the probe that reads `/proc` for the service.
pub struct OnTheBus {
    connection: Connection,
    probe: Arc<Probe>,
}

impl OnTheBus {
    pub fn new(connection: Connection, probe: Arc<Probe>) -> Self {
        Self { connection, probe }
    }
}

impl Peers for OnTheBus {
    fn identify(&self, sender: &str) -> BoxFuture<'_, Result<Program, Unknown>> {
        let sender = sender.to_owned();
        Box::pin(async move {
            let (pid, pidfd) = process_of(&self.connection, &sender).await.map_err(|_| {
                eprintln!("sysdeck-keyringd: the bus does not know the process of {sender}");
                Unknown::Gone
            })?;
            let told = ask(self.probe.clone(), pid, pidfd).await?;
            Ok(Program {
                exe: told.exe,
                hash: told.hash.iter().map(|byte| format!("{byte:02x}")).collect(),
            })
        })
    }
}

/// Asks the probe, on a thread of its own: reading and hashing a file is not for the thread that
/// answers the bus, and not `spawn_blocking`, since the call can be polled by the executor of
/// zbus, which is not a tokio runtime.
async fn ask(
    probe: Arc<Probe>,
    pid: u32,
    pidfd: OwnedFd,
) -> Result<sysdeck_owners::Program, Unknown> {
    let (done, result) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(probe.program(pid, pidfd.as_fd()));
    });
    result
        .await
        .map_err(|_| Unknown::Gone)?
        .map_err(|why| match why {
            Unidentified::Gone => Unknown::Gone,
            Unidentified::Unreadable => Unknown::Unreadable,
        })
}

/// The map of users of this process, as the kernel says it (empty if it cannot be read).
pub fn own_map() -> String {
    std::fs::read_to_string("/proc/self/uid_map").unwrap_or_default()
}

/// Whether a process whose map of users is `map` can tell the programs of its user apart, with a
/// probe that is (`through_socket`) or is not a unit of the user manager behind a socket. It cannot
/// from a user namespace of its own (what systemd makes for a user service that has `ProtectSystem`
/// and the like) with a probe that is its child: the other processes of the user are out of reach
/// there, `/proc/<pid>/exe` is refused, and every program would be denied. It can in the namespace
/// of the machine, where the map of users is the whole range, and with a probe behind a socket,
/// which is outside the namespace.
pub fn can_tell(map: &str, through_socket: bool) -> bool {
    is_whole_map(map) || through_socket
}

fn is_whole_map(map: &str) -> bool {
    let mut lines = map.lines();
    let first = lines
        .next()
        .map(|line| line.split_whitespace().collect::<Vec<_>>());
    first.is_some_and(|fields| fields == ["0", "0", "4294967295"]) && lines.next().is_none()
}

#[cfg(test)]
mod tests;

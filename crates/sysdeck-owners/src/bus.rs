//! The owners told from a connection of the bus: the daemon of the bus says which process it is,
//! and the probe says whether that process runs one of the owners.

use std::{
    os::fd::{AsFd, OwnedFd},
    sync::Arc,
};

use futures_util::future::BoxFuture;
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use zbus::{Connection, fdo::DBusProxy, names::BusName};

use crate::{Denied, Owners, Probe, proven::Proven};

/// The daemon of the session bus, and the probe that reads `/proc` for the service (the service
/// is confined with Landlock and cannot read `/proc/<pid>/exe` of other programs itself).
pub struct OnTheBus {
    connection: Connection,
    probe: Arc<Probe>,
    proven: Proven,
}

impl OnTheBus {
    pub fn new(connection: Connection, probe: Arc<Probe>) -> Self {
        Self {
            connection,
            probe,
            proven: Proven::default(),
        }
    }
}

impl Owners for OnTheBus {
    fn check(&self, sender: &str) -> BoxFuture<'_, Result<(), Denied>> {
        let sender = sender.to_owned();
        Box::pin(async move {
            let (pid, pidfd) = process_of(&self.connection, &sender).await?;
            let probe = self.probe.clone();
            // Reading files is not for the thread that answers the bus. A thread of its own, and
            // not `spawn_blocking`: the call can be polled by the executor of zbus, which is not
            // a tokio runtime (found by the virtual machine test).
            let (done, result) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let _ = done.send(probe.identify(pid, pidfd.as_fd()));
            });
            let told = result.await.map_err(|_| Denied::Unknown)?;
            let verdict = self.proven.settle(&sender, told, self.probe.is_gone());
            if let Some(line) = said_of(&sender, pid, &verdict) {
                eprintln!("sysdeck-owners: {line}");
            }
            verdict
        })
    }
}

/// The process of a connection, held by a descriptor so that its pid cannot be taken by another
/// process while it is looked at. The bus gives the descriptor itself where it can (`ProcessFD`);
/// where it cannot, the descriptor is opened here and the bus is asked again, and a connection
/// whose process is not the same is not told.
///
/// Every no says on stderr which step it was and why, with the pid once it is known: a client
/// that is gone by the time it is asked about is a different thing from one the sandbox hides.
pub async fn process_of(connection: &Connection, sender: &str) -> Result<(u32, OwnedFd), Denied> {
    let name =
        BusName::try_from(sender).map_err(|_| unseen(sender, None, "it is not a bus name"))?;
    let bus = DBusProxy::new(connection)
        .await
        .map_err(|_| unseen(sender, None, "there is no proxy of the bus"))?;
    let credentials = bus
        .get_connection_credentials(name.clone())
        .await
        .map_err(|error| unseen(sender, None, bus_cause(&error)))?;
    let pid = credentials
        .process_id()
        .ok_or_else(|| unseen(sender, None, "the bus gave no pid"))?;
    let known = Some(pid);
    if let Some(pidfd) = credentials.into_process_fd() {
        return Ok((pid, pidfd.into()));
    }
    let raw = i32::try_from(pid).ok().and_then(Pid::from_raw);
    let pidfd = pidfd_open(
        raw.ok_or_else(|| unseen(sender, known, "the pid is not one"))?,
        PidfdFlags::empty(),
    )
    .map_err(|error| unseen(sender, known, &pidfd_cause(error)))?;
    let again = bus
        .get_connection_unix_process_id(name)
        .await
        .map_err(|error| unseen(sender, known, bus_cause(&error)))?;
    (again == pid)
        .then_some((pid, pidfd))
        .ok_or_else(|| unseen(sender, known, "the connection is of another process now"))
}

/// A connection that could not be told, with the step that said so on stderr.
fn unseen(sender: &str, pid: Option<u32>, why: &str) -> Denied {
    eprintln!("sysdeck-owners: {}", account(sender, pid, why));
    Denied::Unknown
}

/// What is said when the probe could not tell the program of `sender`; nothing for any other
/// verdict (a program that is not an owner is told as such by the service).
fn said_of(sender: &str, pid: u32, verdict: &Result<(), Denied>) -> Option<String> {
    (*verdict == Err(Denied::Unknown)).then(|| {
        account(
            sender,
            Some(pid),
            "the probe could not tell which program it is",
        )
    })
}

/// What is said of a connection that could not be told: only what this crate wrote, a pid and a
/// name the bus made, never what the peer sent.
fn account(sender: &str, pid: Option<u32>, why: &str) -> String {
    match pid {
        Some(pid) => format!("{sender} (pid {pid}) could not be told: {why}"),
        None => format!("{sender} could not be told: {why}"),
    }
}

/// Why the bus did not answer about a connection.
fn bus_cause(error: &zbus::fdo::Error) -> &'static str {
    match error {
        zbus::fdo::Error::NameHasNoOwner(_) => "the connection had already gone from the bus",
        zbus::fdo::Error::AccessDenied(_) => "the bus does not tell this program about it",
        _ => "the bus did not answer",
    }
}

/// Why a descriptor of a process could not be opened.
fn pidfd_cause(error: rustix::io::Errno) -> String {
    crate::cause_of(&std::io::Error::from(error)).to_owned()
}

#[cfg(test)]
#[path = "bus_tests.rs"]
mod tests;

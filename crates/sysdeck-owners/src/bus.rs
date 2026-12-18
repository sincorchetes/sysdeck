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
            self.proven.settle(&sender, told, self.probe.is_gone())
        })
    }
}

/// The process of a connection, held by a descriptor so that its pid cannot be taken by another
/// process while it is looked at. The bus gives the descriptor itself where it can (`ProcessFD`);
/// where it cannot, the descriptor is opened here and the bus is asked again, and a connection
/// whose process is not the same is not told.
pub async fn process_of(connection: &Connection, sender: &str) -> Result<(u32, OwnedFd), Denied> {
    let name = BusName::try_from(sender).map_err(|_| Denied::Unknown)?;
    let bus = DBusProxy::new(connection)
        .await
        .map_err(|_| Denied::Unknown)?;
    let credentials = bus
        .get_connection_credentials(name.clone())
        .await
        .map_err(|_| Denied::Unknown)?;
    let pid = credentials.process_id().ok_or(Denied::Unknown)?;
    if let Some(pidfd) = credentials.into_process_fd() {
        return Ok((pid, pidfd.into()));
    }
    let raw = i32::try_from(pid).ok().and_then(Pid::from_raw);
    let pidfd = pidfd_open(raw.ok_or(Denied::Unknown)?, PidfdFlags::empty())
        .map_err(|_| Denied::Unknown)?;
    let again = bus
        .get_connection_unix_process_id(name)
        .await
        .map_err(|_| Denied::Unknown)?;
    (again == pid)
        .then_some((pid, pidfd))
        .ok_or(Denied::Unknown)
}

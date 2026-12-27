//! Who the prompter is. Any program of the session can take the name of the prompter on the bus,
//! and what the prompter answers to "may this program?" is believed and kept: so before that
//! question is asked, the connection that holds the name is told to be the installed
//! `sysdeck-keyring-prompt`, and the question goes to that connection and to no other.
//!
//! The prompter makes its memory private, and from then on nobody can read which file it runs.
//! So it says that it is there **first**, while its file can still be read (`Prompter.Here`, see
//! `desk`), and what was found then is remembered for its connection (`Remembered`), as the
//! owners of the keyring are.

use std::{
    collections::HashSet,
    os::fd::AsFd,
    sync::{Arc, Mutex, PoisonError},
};

use futures_util::future::BoxFuture;
use sysdeck_core::keyring::prompt::NAME;
use sysdeck_owners::{Probe, ROOT, is_installed, process_of};
use zbus::{
    Connection,
    fdo::DBusProxy,
    names::{BusName, WellKnownName},
};

/// The file name of the prompter, as it is installed.
pub const PROGRAM: &str = "sysdeck-keyring-prompt";
/// Connections that are remembered; a session has one prompter at a time.
pub(super) const MOST_REMEMBERED: usize = 64;

/// Whoever can say that a connection of the bus is the installed prompter.
pub trait Identity: Send + Sync {
    fn is_the_prompter(&self, owner: &str) -> BoxFuture<'_, bool>;
}

/// The daemon of the session bus says which process the connection is, the probe says which file
/// it runs and what the file holds, and that file must be of the trusted user and hold the same
/// (`sysdeck_owners::is_installed`). A probe that is gone, a process that is gone and a file that
/// cannot be read are all a no.
pub struct Installed {
    connection: Connection,
    probe: Arc<Probe>,
    program: &'static str,
    trusted: u32,
}

impl Installed {
    /// The prompter that root installed.
    pub fn new(connection: Connection, probe: Arc<Probe>) -> Self {
        Self::of(connection, probe, PROGRAM, ROOT)
    }

    /// The same rule for a file named `program` that `trusted` installed.
    pub fn of(
        connection: Connection,
        probe: Arc<Probe>,
        program: &'static str,
        trusted: u32,
    ) -> Self {
        Self {
            connection,
            probe,
            program,
            trusted,
        }
    }
}

impl Identity for Installed {
    fn is_the_prompter(&self, owner: &str) -> BoxFuture<'_, bool> {
        let owner = owner.to_owned();
        Box::pin(async move {
            let Ok((pid, pidfd)) = process_of(&self.connection, &owner).await else {
                return false;
            };
            let (probe, program, trusted) = (self.probe.clone(), self.program, self.trusted);
            // Reading and hashing files is not for the thread that answers the bus, and not
            // `spawn_blocking`: the call can be polled by the executor of zbus.
            let (done, result) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let told = probe
                    .program(pid, pidfd.as_fd())
                    .map_err(|why| format!("{why:?}"))
                    .and_then(|running| {
                        is_installed(&running, program, trusted).map_err(|why| format!("{why:?}"))
                    });
                let _ = done.send(told);
            });
            match result.await {
                Ok(Ok(())) => true,
                Ok(Err(why)) => {
                    eprintln!(
                        "sysdeck-keyringd: {owner} (pid {pid}) is not the installed {program} \
                         ({why}): it is not asked whether a program may"
                    );
                    false
                }
                Err(_) => false,
            }
        })
    }
}

/// An identity that remembers the connections it said yes to: the name of a connection is never
/// given to another one while the bus lives, and the program behind it cannot be read again once
/// it has made its memory private.
pub struct Remembered<I> {
    pub(super) inner: I,
    pub(super) proven: Mutex<HashSet<String>>,
}

impl<I> Remembered<I> {
    pub fn new(inner: I) -> Self {
        Self {
            inner,
            proven: Mutex::default(),
        }
    }

    fn knows(&self, owner: &str) -> bool {
        self.proven
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(owner)
    }

    fn remember(&self, owner: &str) {
        let mut proven = self.proven.lock().unwrap_or_else(PoisonError::into_inner);
        if proven.len() >= MOST_REMEMBERED {
            proven.clear();
        }
        proven.insert(owner.to_owned());
    }
}

impl<I: Identity> Identity for Remembered<I> {
    fn is_the_prompter(&self, owner: &str) -> BoxFuture<'_, bool> {
        let owner = owner.to_owned();
        Box::pin(async move {
            if self.knows(&owner) {
                return true;
            }
            let told = self.inner.is_the_prompter(&owner).await;
            if told {
                self.remember(&owner);
            }
            told
        })
    }
}

/// The connection that holds the name of the prompter now, after asking the bus to start it as a
/// call to the name would. `None` if nobody holds it.
pub async fn owner_of_the_prompter(connection: &Connection) -> Option<String> {
    let bus = DBusProxy::new(connection).await.ok()?;
    let name = WellKnownName::try_from(NAME).ok()?;
    // Whether it was started now, was running or cannot be started is told by who holds the
    // name next.
    let _ = bus.start_service_by_name(name.clone(), 0).await;
    bus.get_name_owner(BusName::WellKnown(name))
        .await
        .ok()
        .map(|owner| owner.to_string())
}

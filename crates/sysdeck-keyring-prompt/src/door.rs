//! Coming in at the door of the keyring as its prompter (N-01; `docs/design/keyring.md`, "The
//! door"). The keyring tells who the prompter is by the handshake of the door, in which the memory
//! of this window is made private between its two looks. And this window tells that the door is
//! the keyring's: the process that listens on it must be the one that holds the name of the
//! keyring on the bus, for what the user types goes to whoever asks on it.

use std::path::Path;

use sysdeck_core::keyring::{self, door as place, prompt::PATH};
use sysdeck_owners::door::{Role, let_in};
use zbus::{
    Connection,
    connection::Builder,
    fdo::DBusProxy,
    names::{BusName, WellKnownName},
};

use crate::serve::Prompter;

/// Why this window did not come in.
#[derive(Debug, PartialEq, Eq)]
pub enum NotIn {
    /// Nobody holds the name of the keyring: there is nobody to ask for. The keyring is never
    /// started by this.
    NoKeyring,
    /// The door was not there, or did not let this window in.
    Refused(String),
    /// What listens on the door is not the process that holds the name of the keyring.
    NotTheKeyring,
}

impl std::fmt::Display for NotIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKeyring => {
                f.write_str("the keyring is not running: there is nobody to ask for")
            }
            Self::Refused(why) => write!(f, "the door of the keyring did not let it in: {why}"),
            Self::NotTheKeyring => f.write_str("the door is not the keyring's"),
        }
    }
}

impl std::error::Error for NotIn {}

/// The process that holds the name of the keyring on `session`, asked without starting it.
async fn keyring_process(session: &Connection) -> Option<u32> {
    let bus = DBusProxy::new(session).await.ok()?;
    let name = WellKnownName::try_from(keyring::NAME).ok()?;
    let owner = bus.get_name_owner(BusName::WellKnown(name)).await.ok()?;
    bus.get_connection_unix_process_id(BusName::Unique(owner.into_inner()))
        .await
        .ok()
}

/// Comes in at the door under `runtime` and serves `prompter` on it, peer to peer. `private` is
/// run between the two looks of the door: it makes the memory of this window private.
pub async fn come_in(
    session: &Connection,
    runtime: &Path,
    prompter: Prompter,
    private: impl FnOnce() + Send + 'static,
) -> Result<Connection, NotIn> {
    let keyring = keyring_process(session).await.ok_or(NotIn::NoKeyring)?;
    let stream = let_in(&place::path_in(runtime), Role::Prompter, private)
        .await
        .map_err(|error| NotIn::Refused(error.to_string()))?;
    let listening = rustix::net::sockopt::socket_peercred(&stream)
        .map_err(|error| NotIn::Refused(error.to_string()))?;
    if listening.pid.as_raw_nonzero().get().cast_unsigned() != keyring {
        return Err(NotIn::NotTheKeyring);
    }
    Builder::unix_stream(stream)
        .p2p()
        .serve_at(PATH, prompter)
        .build()
        .await
        .map_err(|error| NotIn::Refused(error.to_string()))
}

#[cfg(test)]
mod tests;

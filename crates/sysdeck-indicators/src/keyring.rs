//! The keyring indicator: whether the vault of the user is open, read from `sysdeck-keyringd`
//! on the session bus. It does not start the service: a service that is not running shows the
//! lock if there is a vault on the disk, and no icon if there is none.

use std::path::PathBuf;

use futures_lite::{
    StreamExt,
    future::{block_on, race},
};
use sysdeck_core::keyring::{KeyringProxy, NAME, vault_folder};
use tokio::sync::mpsc;
use zbus::{Connection, fdo::DBusProxy, names::BusName};

use crate::{
    state::{Keyring, State},
    watcher::Server,
};

/// The file of the vault inside its folder.
const VAULT_FILE: &str = "main.vault";

/// What the bar shows: nothing if there is no vault, else whether it is open. A service that
/// is there says it; one that is not there leaves the vault locked.
pub fn state_of(has_vault: bool, status: Option<(bool, bool)>) -> Option<State> {
    let (exists, unlocked) = status.unwrap_or((has_vault, false));
    exists.then_some(State::Keyring(if unlocked {
        Keyring::Unlocked
    } else {
        Keyring::Locked
    }))
}

/// Whether the folder of the vault, if there is one, has the file of the vault.
fn vault_in(folder: Option<PathBuf>) -> bool {
    folder.is_some_and(|folder| folder.join(VAULT_FILE).is_file())
}

fn vault_exists() -> bool {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    vault_in(vault_folder(
        variable("STATE_DIRECTORY"),
        variable("XDG_STATE_HOME"),
        variable("HOME"),
    ))
}

/// The state on `connection`, with `has_vault` the answer for a service that is not there.
pub async fn read_on(connection: &Connection, has_vault: bool) -> Option<State> {
    let bus = DBusProxy::new(connection).await.ok()?;
    let name = BusName::try_from(NAME).ok()?;
    let there = bus.name_has_owner(name).await.unwrap_or(false);
    let status = if there {
        match KeyringProxy::new(connection).await {
            Ok(keyring) => keyring.status().await.ok(),
            Err(_) => None,
        }
    } else {
        None
    };
    state_of(has_vault, status)
}

fn read() -> Option<State> {
    block_on(async {
        let connection = Connection::session().await.ok()?;
        read_on(&connection, vault_exists()).await
    })
}

/// Tells each change: the service coming or going, and the keyring locking or unlocking.
/// It ends when nobody listens, at the next change.
pub async fn follow_on(connection: &Connection, events: &mpsc::Sender<()>) {
    let (Ok(bus), Ok(keyring)) = (
        DBusProxy::new(connection).await,
        KeyringProxy::new(connection).await,
    ) else {
        return;
    };
    let (Ok(mut owners), Ok(mut locked), Ok(mut unlocked)) = (
        bus.receive_name_owner_changed().await,
        keyring.receive_locked().await,
        keyring.receive_unlocked().await,
    ) else {
        return;
    };
    loop {
        let ours = race(
            async {
                let signal = owners.next().await?;
                Some(signal.args().is_ok_and(|args| args.name == NAME))
            },
            race(async { locked.next().await.map(|_| true) }, async {
                unlocked.next().await.map(|_| true)
            }),
        )
        .await;
        match ours {
            None => return,
            Some(false) => {}
            Some(true) => {
                // A full queue already has a reading coming.
                let _ = events.try_send(());
                if events.is_closed() {
                    return;
                }
            }
        }
    }
}

fn follow(events: &mpsc::Sender<()>) {
    block_on(async {
        match Connection::session().await {
            Ok(connection) => follow_on(&connection, events).await,
            Err(error) => eprintln!("sysdeck-indicators: no session bus for the keyring: {error}"),
        }
    });
}

/// The keyring of the session.
pub const SESSION_BUS: Server = Server { read, follow };

#[cfg(test)]
mod tests;

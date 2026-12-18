//! The bus of the session, and the keyring on it.

use std::time::Duration;

use sysdeck_core::keyring::{KeyringProxy, pipe};
use zbus::{Connection, connection::Builder};

/// How often the socket of the bus is looked for.
const STEP: Duration = Duration::from_millis(200);
/// The most a call to the keyring may take; the derivation of a key is a fraction of a second.
const CALL: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The password did not open the vault.
    NotOpened,
    /// There is no vault.
    NoKeyring,
    Other(String),
}

/// The path of the socket in an address like `unix:path=/run/user/1000/bus`, which may go on with
/// more after a comma (`,guid=...`).
fn socket_of(address: &str) -> Option<&str> {
    address.strip_prefix("unix:path=")?.split(',').next()
}

/// Whether the socket of the bus is there, waiting for it up to `limit`.
pub async fn wait_for(address: &str, limit: Duration) -> bool {
    let Some(socket) = socket_of(address) else {
        return false;
    };
    let mut waited = Duration::ZERO;
    loop {
        if std::path::Path::new(socket).exists() {
            return true;
        }
        if waited >= limit {
            return false;
        }
        tokio::time::sleep(STEP).await;
        waited += STEP;
    }
}

fn other(why: &dyn std::fmt::Display) -> Failure {
    Failure::Other(why.to_string())
}

/// A connection to the bus at `address` that the keyring has already told to be one of its
/// owners. The keyring tells a program by its executable, which nobody can read once the
/// program has made its memory private; so the program is told **first**, while its memory is
/// still readable, with a call that carries nothing (`Touch`), and only afterwards makes its
/// memory private and reads the password. The keyring keeps what it found for this connection.
pub async fn connect_as_owner(address: &str) -> Result<Connection, Failure> {
    let connection = Builder::address(address)
        .build()
        .await
        .map_err(|e| other(&e))?;
    let keyring = KeyringProxy::new(&connection)
        .await
        .map_err(|e| other(&e))?;
    keyring.touch().await.map_err(|e| other(&e))?;
    Ok(connection)
}

/// Asks the keyring to open with `password`, which goes in a pipe.
pub async fn unlock(address: &str, password: &str) -> Result<(), Failure> {
    let connection = connect_as_owner(address).await?;
    unlock_on(&connection, password).await
}

/// The same on a connection that is an owner already.
pub async fn unlock_on(connection: &Connection, password: &str) -> Result<(), Failure> {
    let keyring = KeyringProxy::new(connection).await.map_err(|e| other(&e))?;
    let pipe = pipe::give(password).map_err(|_| Failure::Other("no pipe".into()))?;
    let asked = tokio::time::timeout(CALL, keyring.unlock_with_login(pipe.into()))
        .await
        .map_err(|_| Failure::Other("the keyring did not answer".into()))?;
    asked.map_err(|error| match error {
        zbus::Error::MethodError(name, ..) if name.ends_with(".Password") => Failure::NotOpened,
        zbus::Error::MethodError(name, ..) if name.ends_with(".NoVault") => Failure::NoKeyring,
        other => Failure::Other(other.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_is_the_path_and_nothing_after_a_comma() {
        assert_eq!(
            socket_of("unix:path=/run/user/1000/bus"),
            Some("/run/user/1000/bus")
        );
        assert_eq!(
            socket_of("unix:path=/tmp/x/bus,guid=ab12"),
            Some("/tmp/x/bus")
        );
        assert_eq!(socket_of("unix:abstract=x"), None);
        assert_eq!(socket_of("/run/user/1000/bus"), None);
    }
}

//! The keyring, on the thread of the bus: opens it, lists it, and copies what was chosen.

use std::{path::Path, time::Duration};

use sysdeck_core::{
    hardening::keep_memory_private,
    keyring::{KeyringProxy, door, pipe},
};
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::Connection;
use zeroize::Zeroizing;

use crate::{
    entry::{Entry, MOST_ENTRIES},
    search::{Act, Fail},
};

/// How long what was copied stays on the clipboard.
pub const HOLD: Duration = Duration::from_secs(30);

/// Opens the keyring (asking the user if it is closed) and lists it, or says why not. It comes
/// in at the door of the keyring, and makes its memory private between the two looks of the
/// door, before any secret comes (`docs/design/keyring.md`, "The door").
/// `runtime` is the runtime folder of the session, and `private` what makes the memory of this
/// process private: the program's is [`go_private`].
pub async fn open(
    session: &Connection,
    runtime: &Path,
    private: fn(),
) -> Result<(KeyringProxy<'static>, Vec<Entry>), Fail> {
    let owner = door::connection(session, runtime, private)
        .await
        .map_err(|_| Fail::Bus)?;
    let keyring = KeyringProxy::new(&owner).await.map_err(|_| Fail::Bus)?;
    let (exists, open) = keyring.status().await.map_err(|_| Fail::Bus)?;
    if !exists {
        return Err(Fail::NoVault);
    }
    if !open {
        keyring
            .unlock_with_prompt()
            .await
            .map_err(|_| Fail::Locked)?;
    }
    let rows = keyring.list().await.map_err(|_| Fail::Bus)?;
    let entries = rows
        .into_iter()
        .take(MOST_ENTRIES)
        .filter_map(Entry::of)
        .collect();
    Ok((keyring, entries))
}

/// Makes the memory of this program private, at the door of the keyring.
pub fn go_private() {
    keep_memory_private("sysdeck-keyring-search");
}

/// Does what the box asks: copies what was chosen and waits until it is taken off the clipboard,
/// or returns when nothing was chosen.
pub async fn act(
    keyring: &KeyringProxy<'_>,
    acts: &mut UnboundedReceiver<Act>,
) -> Result<(), Fail> {
    match acts.recv().await {
        None | Some(Act::Quit) => Ok(()),
        Some(Act::Text(text)) => keep(Zeroizing::new(text)).await,
        Some(Act::Secret { id, one_time }) => keep(secret(keyring, &id, one_time).await?).await,
    }
}

/// The secret of an entry, or the code that a one-time entry has now.
async fn secret(
    keyring: &KeyringProxy<'_>,
    id: &str,
    one_time: bool,
) -> Result<Zeroizing<String>, Fail> {
    if one_time {
        let (code, _) = keyring.code(id).await.map_err(|_| Fail::Bus)?;
        return Ok(Zeroizing::new(code));
    }
    let fd = keyring.get_secret(id).await.map_err(|_| Fail::Bus)?;
    pipe::take(fd.into()).map_err(|_| Fail::Bus)
}

/// Puts it on the clipboard and waits until it is taken off again.
async fn keep(text: Zeroizing<String>) -> Result<(), Fail> {
    tokio::task::spawn_blocking(move || {
        sysdeck_clipboard::keep_secret(&text, HOLD).map_err(|error| error.to_string())
    })
    .await
    .map_err(|_| Fail::Bus)?
    .map_err(|error| {
        eprintln!("sysdeck-keyring-search: the clipboard: {error}");
        Fail::Bus
    })
}

#[cfg(test)]
mod tests;

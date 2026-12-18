//! The clipboard indicator: whether the history keeps what is copied, read from
//! `sysdeck-clipboardd` on the session bus. It does not start the service: with the service not
//! running there is no icon. The bar is one of the programs that may ask it (`sysdeck-owners`).

use futures_lite::{
    StreamExt,
    future::{block_on, race},
};
use sysdeck_core::clipboard::{ClipboardProxy, NAME};
use tokio::sync::mpsc;
use zbus::{Connection, fdo::DBusProxy, names::BusName};

use crate::{
    state::{Clipboard, State},
    watcher::Server,
};

/// What the bar shows: nothing if the service is not there, else whether it keeps what is copied.
pub fn state_of(paused: Option<bool>) -> Option<State> {
    paused.map(|paused| {
        State::Clipboard(if paused {
            Clipboard::Paused
        } else {
            Clipboard::Keeping
        })
    })
}

/// The state on `connection`.
pub async fn read_on(connection: &Connection) -> Option<State> {
    let bus = DBusProxy::new(connection).await.ok()?;
    let name = BusName::try_from(NAME).ok()?;
    if !bus.name_has_owner(name).await.unwrap_or(false) {
        return None;
    }
    let paused = ClipboardProxy::new(connection)
        .await
        .ok()?
        .paused()
        .await
        .ok();
    state_of(paused)
}

fn read() -> Option<State> {
    block_on(async {
        let connection = Connection::session().await.ok()?;
        read_on(&connection).await
    })
}

/// Tells each change: the service coming or going, and the history pausing or resuming. It ends
/// when nobody listens, at the next change.
pub async fn follow_on(connection: &Connection, events: &mpsc::Sender<()>) {
    let (Ok(bus), Ok(clipboard)) = (
        DBusProxy::new(connection).await,
        ClipboardProxy::new(connection).await,
    ) else {
        return;
    };
    let (Ok(mut owners), Ok(mut changed)) = (
        bus.receive_name_owner_changed().await,
        clipboard.receive_changed().await,
    ) else {
        return;
    };
    loop {
        let ours = race(
            async {
                let signal = owners.next().await?;
                Some(signal.args().is_ok_and(|args| args.name == NAME))
            },
            async { changed.next().await.map(|_| true) },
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
            Err(error) => {
                eprintln!("sysdeck-indicators: no session bus for the clipboard: {error}")
            }
        }
    });
}

/// The clipboard history of the session.
pub const SESSION_BUS: Server = Server { read, follow };

#[cfg(test)]
mod tests;

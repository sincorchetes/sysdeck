//! The clipboard history, on the thread of the bus: comes in at its door, lists it, and puts back
//! what was chosen.

use sysdeck_core::{
    clipboard::{self, ClipboardProxy},
    hardening::keep_memory_private,
};
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::Connection;

use crate::{
    entry::{Entry, MOST_ENTRIES},
    search::Act,
};

/// Comes in at the door of the history of `session`, making the memory of the box private
/// between the two looks of the door, before any text of the history comes.
pub async fn come_in(session: &Connection) -> zbus::Result<Connection> {
    clipboard::reach(session, || keep_memory_private("sysdeck-clipboard-search")).await
}

/// Lists the history on `history`, the connection the box came in with, or `None` when the
/// service does not answer.
pub async fn open(history: &Connection) -> Option<(ClipboardProxy<'static>, Vec<Entry>)> {
    let history = ClipboardProxy::new(history).await.ok()?;
    let rows = history.list(MOST_ENTRIES as u32).await.ok()?;
    let entries = rows.into_iter().take(MOST_ENTRIES).map(Entry::of).collect();
    Some((history, entries))
}

/// Does what the box asks: puts the chosen entry back on the clipboard, or returns when nothing
/// was chosen. Says whether it was done.
pub async fn act(history: &ClipboardProxy<'_>, acts: &mut UnboundedReceiver<Act>) -> bool {
    match acts.recv().await {
        None | Some(Act::Quit) => true,
        Some(Act::Select(id)) => history.select(id).await.is_ok(),
    }
}

#[cfg(test)]
mod tests;

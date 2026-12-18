//! The clipboard history, on the thread of the bus: lists it, and puts back what was chosen.

use sysdeck_core::{clipboard::ClipboardProxy, hardening::keep_memory_private};
use tokio::sync::mpsc::UnboundedReceiver;
use zbus::Connection;

use crate::{
    entry::{Entry, MOST_ENTRIES},
    search::Act,
};

/// Lists the history, or `None` when the service is not there (or does not let the box in).
pub async fn open(session: &Connection) -> Option<(ClipboardProxy<'static>, Vec<Entry>)> {
    let history = ClipboardProxy::new(session).await.ok()?;
    // The clipboard tells its callers by their executable, which nobody can read once the memory
    // is private: it is told first, with a call that carries nothing, and only then is the
    // memory made private, before any text of the history comes.
    let _ = history.paused().await;
    keep_memory_private("sysdeck-clipboard-search");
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

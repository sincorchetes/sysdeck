//! Writing a change to the file, on a task of its own: the disk is not touched on the thread
//! that draws.

use sysdeck_core::{
    clipboard::{self, ClipboardProxy},
    config::Store,
    printing_service::{self, PrintingProxy},
};
use sysdeck_panel::Job;
use tokio::task;
use zbus::Connection;

use crate::{ID, model::Change};

/// What the job tells the panel: whether the change was written.
#[derive(Debug)]
pub struct Saved(pub Result<(), String>);

/// The services of the session that read a setting of their own and are told when it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reader {
    Clipboard,
    Printing,
}

fn reader_of(change: &Change) -> Option<Reader> {
    match change {
        Change::Clipboard(_) => Some(Reader::Clipboard),
        Change::PrintingTitles(_) => Some(Reader::Printing),
        _ => None,
    }
}

pub fn save(store: Store, change: Change) -> Job {
    let reader = reader_of(&change);
    Job::new(ID, move |out| async move {
        let written = task::spawn_blocking(move || store.update(|c| change.apply(c))).await;
        let result = match written {
            Ok(done) => done.map_err(|e| e.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if let (Some(reader), true) = (reader, result.is_ok())
            && let Ok(session) = Connection::session().await
        {
            match reader {
                // Each is told at its door, which the TUI comes in at as it is.
                Reader::Clipboard => match clipboard::reach(&session, || {}).await {
                    Ok(history) => reload_clipboard(&history).await,
                    Err(_) => false,
                },
                Reader::Printing => match printing_service::reach(&session, || {}).await {
                    Ok(service) => reload_printing(&service).await,
                    Err(_) => false,
                },
            };
        }
        out.send(Saved(result)).await;
    })
}

/// Tells the clipboard history to read its settings again. The history may not be running, and
/// then there is nothing to tell: the choice is read when it starts.
pub(crate) async fn reload_clipboard(connection: &Connection) -> bool {
    match ClipboardProxy::new(connection).await {
        Ok(proxy) => proxy.reload().await.is_ok(),
        Err(_) => false,
    }
}

/// The same for the printing service, which may not be running either.
pub(crate) async fn reload_printing(connection: &Connection) -> bool {
    match PrintingProxy::new(connection).await {
        Ok(proxy) => proxy.reload().await.is_ok(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests;

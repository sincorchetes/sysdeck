//! Writing a change to the file, on a task of its own: the disk is not touched on the thread
//! that draws.

use sysdeck_core::{clipboard::ClipboardProxy, config::Store};
use sysdeck_panel::Job;
use tokio::task;
use zbus::Connection;

use crate::{ID, model::Change};

/// What the job tells the panel: whether the change was written.
#[derive(Debug)]
pub struct Saved(pub Result<(), String>);

pub fn save(store: Store, change: Change) -> Job {
    let clipboard = matches!(change, Change::Clipboard(_));
    Job::new(ID, move |out| async move {
        let written = task::spawn_blocking(move || store.update(|c| change.apply(c))).await;
        let result = match written {
            Ok(done) => done.map_err(|e| e.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if clipboard
            && result.is_ok()
            && let Ok(session) = Connection::session().await
        {
            reload_clipboard(&session).await;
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

#[cfg(test)]
mod tests;

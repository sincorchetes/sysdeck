//! The job of the tab: reads the arrays now, when UDisks2 announces a change, and every so
//! often (sooner while an array is working), and does what it is asked.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use super::{
    model::Snapshot,
    storage::{Action, Storage, Trouble},
};

/// How often the arrays are read when nothing has been announced.
pub const REFRESH: Duration = Duration::from_secs(10);
/// How often while one is checking, rebuilding or growing, to show its progress.
pub const WORKING: Duration = Duration::from_secs(3);
/// How long to wait after a change before reading, so that a burst costs one reading.
pub const SETTLE: Duration = Duration::from_millis(300);
const QUEUED_EVENTS: usize = 8;

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    State(Result<Snapshot, Trouble>),
    /// A change finished: `Ok`, or why it did not.
    Done(Result<(), Trouble>),
}

pub fn job(storage: Arc<dyn Storage>, commands: mpsc::Receiver<Action>, id: &'static str) -> Job {
    Job::new(id, move |out| async move {
        watch(storage, commands, out, REFRESH).await;
    })
}

fn working(snapshot: &Result<Snapshot, Trouble>) -> bool {
    snapshot.as_ref().is_ok_and(|s| {
        s.arrays
            .iter()
            .any(|a| a.running && !matches!(a.sync_action.as_str(), "" | "idle"))
    })
}

/// Reads at once, again after each change and each command, and carries the commands out.
pub async fn watch(
    storage: Arc<dyn Storage>,
    mut commands: mpsc::Receiver<Action>,
    out: Outbox,
    refresh: Duration,
) {
    let (events, mut changes) = mpsc::channel(QUEUED_EVENTS);
    let watcher = Arc::clone(&storage);
    tokio::spawn(async move {
        // Without the signals the panel still reads every `refresh`.
        let _ = watcher.watch(events).await;
    });
    loop {
        let snapshot = storage.read().await;
        let next = if working(&snapshot) {
            WORKING.min(refresh)
        } else {
            refresh
        };
        if !out.send(Message::State(snapshot)).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(action) = command else { return };
                let done = storage.act(action).await;
                if !out.send(Message::Done(done)).await {
                    return;
                }
            }
            change = changes.recv() => {
                if change.is_some() {
                    tokio::time::sleep(SETTLE).await;
                    while changes.try_recv().is_ok() {}
                }
            }
            () = out.rest(next) => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

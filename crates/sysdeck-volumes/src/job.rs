//! The job of a tab: reads the system now, when UDisks2 announces a change, and every so often
//! (sooner while something is working), and does what it is asked.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::storage::{Storage, Trouble};

/// How often the system is read when nothing has been announced.
pub const REFRESH: Duration = Duration::from_secs(10);
/// How often while something is working, to show its progress.
pub const WORKING: Duration = Duration::from_secs(3);
/// How long to wait after a change before reading, so that a burst costs one reading.
pub const SETTLE: Duration = Duration::from_millis(300);
const QUEUED_EVENTS: usize = 8;

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message<S> {
    State(Result<S, Trouble>),
    /// A change finished: `Ok`, or why it did not.
    Done(Result<(), Trouble>),
}

pub type Source<S, A> = dyn Storage<Snapshot = S, Action = A>;

pub fn job<S, A>(storage: Arc<Source<S, A>>, commands: mpsc::Receiver<A>, id: &'static str) -> Job
where
    S: Send + 'static,
    A: Send + 'static,
{
    Job::new(id, move |out| async move {
        watch(storage, commands, out, REFRESH).await;
    })
}

/// Reads at once, again after each change and each command, and carries the commands out.
pub async fn watch<S, A>(
    storage: Arc<Source<S, A>>,
    mut commands: mpsc::Receiver<A>,
    out: Outbox,
    refresh: Duration,
) where
    S: Send + 'static,
    A: Send + 'static,
{
    let (events, mut changes) = mpsc::channel(QUEUED_EVENTS);
    let watcher = Arc::clone(&storage);
    tokio::spawn(async move {
        // Without the signals the panel still reads every `refresh`.
        let _ = watcher.watch(events).await;
    });
    loop {
        let snapshot = storage.read().await;
        let busy = snapshot.as_ref().is_ok_and(|s| storage.working(s));
        let next = if busy { WORKING.min(refresh) } else { refresh };
        if !out.send(Message::State(snapshot)).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(action) = command else { return };
                let done = storage.act(action).await;
                if !out.send(Message::<S>::Done(done)).await {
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

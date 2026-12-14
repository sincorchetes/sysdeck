//! The job that keeps the panel up to date and does what it asks. AccountsService says when
//! something changed (a watcher that stays connected); the job then reads everything again, after
//! a short pause so that a burst of signals costs one reading. A reading also comes now and then
//! in case a signal was missed (`/etc/group` says nothing when it changes), and right after each
//! change.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    ID,
    accounts::{Accounts, Action, Trouble},
    model::Snapshot,
};

/// Signals kept while the job is busy; more add nothing, since a reading is already coming.
const QUEUED_EVENTS: usize = 64;

/// The waits of the job.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// A reading in case a signal was missed.
    pub fallback: Duration,
    /// How long a burst of signals is let to finish before reading.
    pub settle: Duration,
    /// How long to wait before following the service again after the connection was lost.
    pub retry: Duration,
}

pub const TIMING: Timing = Timing {
    fallback: Duration::from_secs(10),
    settle: Duration::from_millis(200),
    retry: Duration::from_secs(5),
};

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Trouble>),
    /// A change was made, or why not.
    Done(Result<(), Trouble>),
}

/// The job, to be started once. It ends when the panel or the UI is gone.
pub fn job(accounts: Arc<dyn Accounts>, actions: mpsc::Receiver<Action>) -> Job {
    Job::new(ID, move |out| run(accounts, actions, out, TIMING))
}

pub async fn run(
    accounts: Arc<dyn Accounts>,
    mut actions: mpsc::Receiver<Action>,
    out: Outbox,
    timing: Timing,
) {
    let (sender, mut events) = mpsc::channel(QUEUED_EVENTS);
    let _watcher = Watcher(tokio::spawn(follow(
        Arc::clone(&accounts),
        sender,
        timing.retry,
    )));
    let mut tick = tokio::time::interval(timing.fallback);
    loop {
        tokio::select! {
            _ = out.tick(&mut tick) => {}
            event = events.recv() => {
                if event.is_none() { return }
                tokio::time::sleep(timing.settle).await;
                while events.try_recv().is_ok() {}
            }
            action = actions.recv() => {
                let Some(action) = action else { return };
                if !out.send(Message::Done(accounts.act(action).await)).await { return }
            }
        }
        if !out.send(Message::Snapshot(accounts.read().await)).await {
            return;
        }
    }
}

/// Follows the service, and follows it again after a pause whenever the connection is lost,
/// until nobody listens any more.
async fn follow(accounts: Arc<dyn Accounts>, events: mpsc::Sender<()>, retry: Duration) {
    while !events.is_closed() {
        let _ = accounts.watch(events.clone()).await;
        tokio::time::sleep(retry).await;
    }
}

/// Ends the watcher with the job.
struct Watcher(JoinHandle<()>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests;

/// The fake service of the job's tests, for the panel's too.
#[cfg(test)]
pub(crate) mod tests_support {
    pub use super::tests::Fake;
}

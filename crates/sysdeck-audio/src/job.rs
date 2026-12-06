//! The job that reads the sound server every couple of seconds and does what the panel asks.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    model::Snapshot,
    sound::{Action, Sound, Trouble},
};

/// How often the server is read.
pub const EVERY: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Trouble>),
    /// A change was made, or why not.
    Done(Result<(), Trouble>),
}

/// The job, to be started once. It ends when the panel or the UI is gone.
pub fn job(sound: Arc<dyn Sound>, actions: mpsc::Receiver<Action>) -> Job {
    Job::new(ID, move |out| run(sound, actions, out, EVERY))
}

pub async fn run(
    sound: Arc<dyn Sound>,
    mut actions: mpsc::Receiver<Action>,
    out: Outbox,
    every: Duration,
) {
    let mut tick = tokio::time::interval(every);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if !out.send(Message::Snapshot(sound.read().await)).await { return }
            }
            action = actions.recv() => {
                let Some(action) = action else { return };
                if !out.send(Message::Done(sound.act(action).await)).await { return }
                // What changed is read at once instead of waiting for the next turn.
                if !out.send(Message::Snapshot(sound.read().await)).await { return }
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// The fake sound server of the job's tests, for the panel's too.
#[cfg(test)]
pub(crate) mod tests_support {
    pub use super::tests::Fake;
}

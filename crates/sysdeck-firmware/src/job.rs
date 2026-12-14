//! Background job of the Firmware panel: watches `org.freedesktop.fwupd` signals, refreshes on
//! actions and periodic fallback ticks, and streams snapshots back to the panel.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    ID,
    backend::{Action, Firmware, Trouble},
    model::Snapshot,
};

const QUEUED_EVENTS: usize = 64;

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub fallback: Duration,
    pub settle: Duration,
    pub retry: Duration,
}

pub const TIMING: Timing = Timing {
    fallback: Duration::from_secs(15),
    settle: Duration::from_millis(250),
    retry: Duration::from_secs(5),
};

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Trouble>),
    Done(Result<(), Trouble>),
}

pub fn job(firmware: Arc<dyn Firmware>, actions: mpsc::Receiver<Action>) -> Job {
    Job::new(ID, move |out| run(firmware, actions, out, TIMING))
}

pub async fn run(
    firmware: Arc<dyn Firmware>,
    mut actions: mpsc::Receiver<Action>,
    out: Outbox,
    timing: Timing,
) {
    let (sender, mut events) = mpsc::channel(QUEUED_EVENTS);
    let _watcher = Watcher(tokio::spawn(follow(
        Arc::clone(&firmware),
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
                if !out.send(Message::Done(firmware.act(action).await)).await { return }
            }
        }
        if !out.send(Message::Snapshot(firmware.read().await)).await {
            return;
        }
    }
}

async fn follow(firmware: Arc<dyn Firmware>, events: mpsc::Sender<()>, retry: Duration) {
    while !events.is_closed() {
        let _ = firmware.watch(events.clone()).await;
        tokio::time::sleep(retry).await;
    }
}

struct Watcher(JoinHandle<()>);

impl Drop for Watcher {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) mod tests_support {
    pub use super::tests::Fake;
}

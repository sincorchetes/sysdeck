//! Background job of the USB & Thunderbolt panel: watches `org.usbguard1` and
//! `org.freedesktop.bolt` signals, polls every 5 seconds so bare `/sys/bus/usb/devices` hotplugs
//! appear without USBGuard, executes user actions, and refreshes immediately after each action.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    ID,
    backend::{Action, Peripherals, Trouble},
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
    fallback: Duration::from_secs(5),
    settle: Duration::from_millis(200),
    retry: Duration::from_secs(5),
};

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Trouble>),
    Done(Result<(), Trouble>),
}

pub fn job(peripherals: Arc<dyn Peripherals>, actions: mpsc::Receiver<Action>) -> Job {
    Job::new(ID, move |out| run(peripherals, actions, out, TIMING))
}

pub async fn run(
    peripherals: Arc<dyn Peripherals>,
    mut actions: mpsc::Receiver<Action>,
    out: Outbox,
    timing: Timing,
) {
    let (sender, mut events) = mpsc::channel(QUEUED_EVENTS);
    let _watcher = Watcher(tokio::spawn(follow(
        Arc::clone(&peripherals),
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
                if !out.send(Message::Done(peripherals.act(action).await)).await { return }
            }
        }
        if !out.send(Message::Snapshot(peripherals.read().await)).await {
            return;
        }
    }
}

async fn follow(peripherals: Arc<dyn Peripherals>, events: mpsc::Sender<()>, retry: Duration) {
    while !events.is_closed() {
        let _ = peripherals.watch(events.clone()).await;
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

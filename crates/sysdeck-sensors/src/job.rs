//! The job that reads the sensors once a second. Reading is a few hundred small files, so it
//! runs on a blocking task and never on the thread that draws.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{task, time::interval};

use crate::{ID, model::Snapshot, sysfs::Source};

/// How often the sensors are read.
pub const EVERY: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub enum Message {
    Snapshot(Snapshot),
}

/// The job, to be started once. It ends when the UI is gone.
pub fn job(source: Arc<dyn Source>) -> Job {
    Job::new(ID, move |out| sample(source, out, EVERY))
}

pub async fn sample(source: Arc<dyn Source>, out: Outbox, every: Duration) {
    let mut tick = interval(every);
    loop {
        tick.tick().await;
        let reader = Arc::clone(&source);
        let Ok(snapshot) = task::spawn_blocking(move || reader.read()).await else {
            return;
        };
        if !out.send(Message::Snapshot(snapshot)).await {
            return;
        }
    }
}

#[cfg(test)]
mod tests;

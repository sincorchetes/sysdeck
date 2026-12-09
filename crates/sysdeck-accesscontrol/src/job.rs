//! The job that reads the machine each time the panel asks. It changes nothing.

use std::sync::Arc;

use sysdeck_core::security::mac::{Mac, Status};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    event::Event,
    journal::{Source, Trouble},
};

/// What the job answers.
#[derive(Debug)]
pub struct Reading {
    pub status: Status,
    /// Left empty when the machine has no access control: there is nothing to look for.
    pub events: Result<Vec<Event>, Trouble>,
}

/// The job, to be started once. It ends when the panel or the UI is gone. Each ask is one reading,
/// done on a thread of its own, as it blocks.
pub fn job(source: Arc<dyn Source>, asks: mpsc::Receiver<()>) -> Job {
    Job::new(ID, move |out| run(source, asks, out))
}

async fn run(source: Arc<dyn Source>, mut asks: mpsc::Receiver<()>, out: Outbox) {
    while asks.recv().await.is_some() {
        let source = Arc::clone(&source);
        let reading = tokio::task::spawn_blocking(move || read(source.as_ref()))
            .await
            .unwrap_or_else(|_| Reading {
                status: Status::default(),
                events: Err(Trouble::Other("the reading stopped".into())),
            });
        if !out.send(reading).await {
            return;
        }
    }
}

fn read(source: &dyn Source) -> Reading {
    let status = source.status();
    let events = if status.mac == Mac::None {
        Ok(vec![])
    } else {
        source.events()
    };
    Reading { status, events }
}

#[cfg(test)]
pub(crate) mod tests;

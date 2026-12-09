//! The job that reads the journal each time the panel asks. It changes nothing.

use std::sync::Arc;

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    journal::{Source, Trouble},
    record::Record,
};

/// What the job answers.
#[derive(Debug)]
pub struct Reading(pub Result<Vec<Record>, Trouble>);

/// The job, to be started once. It ends when the panel or the UI is gone. Each ask is one reading,
/// done on a thread of its own, as it blocks.
pub fn job(source: Arc<dyn Source>, asks: mpsc::Receiver<()>) -> Job {
    Job::new(ID, move |out| run(source, asks, out))
}

async fn run(source: Arc<dyn Source>, mut asks: mpsc::Receiver<()>, out: Outbox) {
    while asks.recv().await.is_some() {
        let source = Arc::clone(&source);
        let result = tokio::task::spawn_blocking(move || source.newest())
            .await
            .unwrap_or_else(|_| Err(Trouble::Other("the reading stopped".into())));
        if !out.send(Reading(result)).await {
            return;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

//! The job that reads the journal each time the panel asks. It changes nothing.

use std::sync::Arc;

use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    journal::{Record, Source, Trouble},
};

/// What the job answers.
#[derive(Debug)]
pub struct Reading(pub Result<Vec<Record>, Trouble>);

/// The job, to be started once. It ends when the panel or the UI is gone. Each ask is one reading.
/// The journal is read on a thread of its own, as it blocks.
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
pub(crate) mod tests {
    use sysdeck_panel::Update;

    use super::*;

    /// A journal with the given records, or one that refuses.
    pub struct Fake(pub Result<Vec<Record>, Trouble>);

    impl Source for Fake {
        fn newest(&self) -> Result<Vec<Record>, Trouble> {
            self.0.clone()
        }
    }

    pub fn record(unit: &str, message: &str, time: u64) -> Record {
        Record {
            time,
            unit: unit.into(),
            message: message.into(),
            refused: crate::journal::is_refused(message),
        }
    }

    async fn answer(fake: Fake) -> Reading {
        let (asks, waiting) = mpsc::channel(1);
        let (tx, mut updates) = mpsc::channel::<Update>(4);
        tokio::spawn(job(Arc::new(fake), waiting).into_future(tx));
        asks.send(()).await.unwrap();
        *updates
            .recv()
            .await
            .unwrap()
            .message
            .downcast::<Reading>()
            .unwrap()
    }

    #[tokio::test]
    async fn each_ask_is_answered_with_what_the_journal_has() {
        let reading = answer(Fake(Ok(vec![record("a", "uid 1 asked x", 5)]))).await;
        assert_eq!(reading.0.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_journal_that_cannot_be_read_is_reported_not_raised() {
        assert_eq!(
            answer(Fake(Err(Trouble::Unreadable))).await.0,
            Err(Trouble::Unreadable)
        );
    }

    #[tokio::test]
    async fn the_job_ends_when_the_panel_is_gone() {
        let (asks, waiting) = mpsc::channel(1);
        let (tx, _updates) = mpsc::channel::<Update>(1);
        let done = tokio::spawn(job(Arc::new(Fake(Ok(vec![]))), waiting).into_future(tx));
        drop(asks);
        done.await.unwrap();
    }
}

//! Background work a panel asks the shell to run, and the way it reports back.
//!
//! The shell owns the channel; a panel never sees it. A [`Job`] gets an [`Outbox`]
//! that tags every message with the panel's id, and the shell hands each message to
//! the panel with that id, which downcasts it to its own message type.

use std::{any::Any, future::Future, pin::Pin};

use tokio::sync::mpsc;

/// A message from a job to its panel. The panel knows the concrete type.
pub type Message = Box<dyn Any + Send>;

/// A message on its way to the panel with this id.
#[derive(Debug)]
pub struct Update {
    pub panel: &'static str,
    pub message: Message,
}

/// Where a job sends its results.
#[derive(Debug, Clone)]
pub struct Outbox {
    panel: &'static str,
    tx: mpsc::Sender<Update>,
}

impl Outbox {
    pub fn new(panel: &'static str, tx: mpsc::Sender<Update>) -> Self {
        Self { panel, tx }
    }

    /// Sends a message to the panel. `false` means the UI is gone and the job should stop.
    pub async fn send<T: Any + Send>(&self, message: T) -> bool {
        let update = Update {
            panel: self.panel,
            message: Box::new(message),
        };
        self.tx.send(update).await.is_ok()
    }
}

type Work = Box<dyn FnOnce(Outbox) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send>;

/// Work for the shell to spawn: an async task that reports through an [`Outbox`].
pub struct Job {
    panel: &'static str,
    work: Work,
}

impl Job {
    pub fn new<F, Fut>(panel: &'static str, work: F) -> Self
    where
        F: FnOnce(Outbox) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        Self {
            panel,
            work: Box::new(move |outbox| Box::pin(work(outbox))),
        }
    }

    /// The id of the panel that asked for this job.
    pub fn panel(&self) -> &'static str {
        self.panel
    }

    /// The task to spawn, wired to the shell's channel.
    pub fn into_future(self, tx: mpsc::Sender<Update>) -> impl Future<Output = ()> + Send {
        (self.work)(Outbox::new(self.panel, tx))
    }
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Job").field("panel", &self.panel).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_job_reports_tagged_with_its_panel() {
        let (tx, mut rx) = mpsc::channel(4);
        let job = Job::new("demo", |out| async move {
            out.send(7_u32).await;
        });
        assert_eq!(job.panel(), "demo");
        job.into_future(tx).await;

        let update = rx.recv().await.unwrap();
        assert_eq!(update.panel, "demo");
        assert_eq!(*update.message.downcast::<u32>().unwrap(), 7);
    }

    #[tokio::test]
    async fn sending_tells_whether_the_ui_is_still_there() {
        let (tx, rx) = mpsc::channel(4);
        let out = Outbox::new("demo", tx);
        assert!(out.send(1_u8).await);
        drop(rx);
        assert!(!out.send(2_u8).await);
    }
}

#[cfg(test)]
mod debug_tests {
    use super::*;

    #[test]
    fn a_job_prints_the_panel_it_belongs_to() {
        let job = Job::new("demo", |_| async {});
        assert_eq!(format!("{job:?}"), r#"Job { panel: "demo" }"#);
    }
}

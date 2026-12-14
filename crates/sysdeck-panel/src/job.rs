//! Background work a panel asks the shell to run, and the way it reports back.
//!
//! The shell owns the channel; a panel never sees it. A [`Job`] gets an [`Outbox`]
//! that tags every message with the panel's id, and the shell hands each message to
//! the panel with that id, which downcasts it to its own message type.

use std::{any::Any, future::Future, pin::Pin, time::Duration};

use tokio::{sync::mpsc, time::Interval};

use crate::visibility::{Seen, Visibility};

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
    seen: Seen,
}

impl Outbox {
    /// An outbox for a panel that is always on screen: what has no shell to say otherwise.
    pub fn new(panel: &'static str, tx: mpsc::Sender<Update>) -> Self {
        Self {
            panel,
            tx,
            seen: Seen::always(),
        }
    }

    /// The same, told by the shell whether the panel is on screen.
    pub fn watching(self, seen: Seen) -> Self {
        Self { seen, ..self }
    }

    /// Rests `every` before the next reading, and, if the panel is not on screen by then,
    /// goes on resting until it is. A job that samples something now and then uses this
    /// where it would sleep, so that a panel nobody looks at does not wake the program.
    pub async fn rest(&self, every: Duration) {
        tokio::time::sleep(every).await;
        self.when_shown().await;
    }

    /// The same for a job that is driven by an [`Interval`].
    pub async fn tick(&self, interval: &mut Interval) {
        interval.tick().await;
        self.when_shown().await;
    }

    /// Waits until the panel is on screen; at once if it is.
    pub async fn when_shown(&self) {
        self.seen.clone().shown().await;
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

    /// The same, with the shell telling the job whether its panel is on screen.
    pub fn into_future_in(
        self,
        tx: mpsc::Sender<Update>,
        visibility: &Visibility,
    ) -> impl Future<Output = ()> + Send + use<> {
        let outbox = Outbox::new(self.panel, tx).watching(visibility.watch(self.panel));
        (self.work)(outbox)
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

    const SHORT: Duration = Duration::from_millis(20);
    const WAIT: Duration = Duration::from_millis(150);
    const SOON: Duration = Duration::from_millis(500);

    /// A job that reads, tells and rests, as those that sample do.
    fn sampler(visibility: &Visibility) -> (mpsc::Receiver<Update>, tokio::task::JoinHandle<()>) {
        let (tx, rx) = mpsc::channel(64);
        let job = Job::new("demo", |out| async move {
            let mut reading = 0_u32;
            loop {
                reading += 1;
                if !out.send(reading).await {
                    return;
                }
                out.rest(SHORT).await;
            }
        });
        (rx, tokio::spawn(job.into_future_in(tx, visibility)))
    }

    #[tokio::test]
    async fn a_panel_that_is_shown_is_sampled_over_and_over() {
        let visibility = Visibility::default();
        visibility.show_only(Some("demo"));
        let (mut rx, task) = sampler(&visibility);
        for _ in 0..3 {
            tokio::time::timeout(SOON, rx.recv())
                .await
                .unwrap()
                .unwrap();
        }
        task.abort();
    }

    #[tokio::test]
    async fn a_panel_that_is_not_shown_stops_being_sampled_and_goes_on_when_it_is() {
        let visibility = Visibility::default();
        visibility.show_only(Some("demo"));
        let (mut rx, task) = sampler(&visibility);
        tokio::time::timeout(SOON, rx.recv())
            .await
            .unwrap()
            .unwrap();
        visibility.show_only(Some("another"));
        // What was on its way is told; then nothing, however long it is waited for.
        tokio::time::sleep(WAIT).await;
        while rx.try_recv().is_ok() {}
        tokio::time::sleep(WAIT).await;
        assert!(rx.try_recv().is_err(), "a hidden panel was sampled");
        visibility.show_only(Some("demo"));
        tokio::time::timeout(SOON, rx.recv())
            .await
            .unwrap()
            .unwrap();
        task.abort();
    }

    #[tokio::test]
    async fn an_interval_rests_while_the_panel_is_hidden_too() {
        let visibility = Visibility::default();
        let out = Outbox::new("demo", mpsc::channel(1).0).watching(visibility.watch("demo"));
        let mut tick = tokio::time::interval(SHORT);
        tick.tick().await;
        let waiting = tokio::spawn(async move { out.tick(&mut tick).await });
        tokio::time::sleep(WAIT).await;
        assert!(!waiting.is_finished(), "it ticked with the panel hidden");
        visibility.show_only(Some("demo"));
        tokio::time::timeout(SOON, waiting).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn an_outbox_made_with_no_shell_never_waits_to_be_shown() {
        let out = Outbox::new("demo", mpsc::channel(1).0);
        tokio::time::timeout(SOON, out.rest(SHORT)).await.unwrap();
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

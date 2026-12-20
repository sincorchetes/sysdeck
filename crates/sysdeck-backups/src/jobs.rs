//! The work on a task of its own: the bus is never asked on the thread that draws.
//!
//! A restore is **one task**: it begins the restore, tells the panel the job, and then asks about it
//! every second until it ends, so that nothing has to be started from the panel when an answer comes.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sysdeck_panel::{Job, Outbox};
use tokio::time::timeout;

use crate::{
    ID,
    client::BackupsClient,
    model::{Entry, Failure, Listing, Pin, Snapshot, Status},
    state::{Command, MOST_MISSES, ends},
};

/// How often a restore that goes is asked about.
pub const ASK_EVERY: Duration = Duration::from_secs(1);
/// A question about a restore is quick: the service answers from memory.
const ASK_WAIT: Duration = Duration::from_secs(10);

/// What a task tells the panel. A folder, a restore and a stop say which they are for, so that the
/// answer to something that is not on screen any more is known for what it is.
pub enum Reply {
    Snapshots(Result<Listing<Snapshot>, Failure>),
    Tree {
        snapshot: String,
        path: String,
        read: Result<Listing<Entry>, Failure>,
    },
    Started {
        pin: Pin,
        read: Result<String, Failure>,
    },
    Polled {
        job: String,
        read: Result<Status, Failure>,
    },
    Stopped {
        job: String,
        read: Result<(), Failure>,
    },
}

/// A job that is asked while the panel is there and `live` is up.
pub fn run(client: Arc<dyn BackupsClient>, command: Command, live: Arc<AtomicBool>) -> Job {
    Job::new(ID, move |out| async move {
        match command {
            Command::Snapshots => {
                out.send(Reply::Snapshots(client.snapshots().await)).await;
            }
            Command::Tree { snapshot, path } => {
                let read = client.tree(&snapshot, &path).await;
                out.send(Reply::Tree {
                    snapshot,
                    path,
                    read,
                })
                .await;
            }
            Command::Restore(pin) => follow(client.as_ref(), pin, &live, &out).await,
            Command::Stop(job) => {
                let read = limited(client.cancel(&job)).await;
                out.send(Reply::Stopped { job, read }).await;
            }
        }
    })
}

/// A request for a run may have to wait for the person to type a password to polkit: it has this long
/// (the service itself waits 20 seconds for the run to say that it began).
const RUN_WAIT: Duration = Duration::from_secs(120);

/// A question that does not wait for ever.
pub(crate) async fn limited<T>(
    question: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    timeout(ASK_WAIT, question)
        .await
        .unwrap_or(Err(Failure::TimedOut))
}

/// Begins the restore and asks about it until it ends, the panel does not want it, or the service
/// cannot be asked any more.
async fn follow(client: &dyn BackupsClient, pin: Pin, live: &AtomicBool, out: &Outbox) {
    let began = client.start(&pin).await;
    let job = began.clone();
    if !out.send(Reply::Started { pin, read: began }).await {
        return;
    }
    let Ok(job) = job else {
        return;
    };
    let mut misses = 0;
    loop {
        out.rest(ASK_EVERY).await;
        if !live.load(Ordering::SeqCst) {
            return;
        }
        let read = limited(client.status(&job)).await;
        misses = if read.is_err() { misses + 1 } else { 0 };
        let last = ends(&read) || misses >= MOST_MISSES;
        let told = out
            .send(Reply::Polled {
                job: job.clone(),
                read,
            })
            .await;
        if last || !told {
            return;
        }
    }
}

#[cfg(test)]
mod tests;

/// A request for a run, with the time that a password takes.
pub(crate) async fn limited_run(
    question: impl Future<Output = Result<String, Failure>>,
) -> Result<String, Failure> {
    timeout(RUN_WAIT, question)
        .await
        .unwrap_or(Err(Failure::TimedOut))
}

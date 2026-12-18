//! The work on a task of its own: the socket of cupsd is not read on the thread that draws, and
//! the blocking client runs where blocking is allowed.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::task::spawn_blocking;

use crate::{
    ID,
    backend::PrintBackend,
    work::{Reply, Request, run},
};

/// How often the queue is read while the panel is on screen.
pub const JOBS_EVERY: Duration = Duration::from_secs(3);
/// How often the printers are read while the panel is on screen.
pub const PRINTERS_EVERY: Duration = Duration::from_secs(10);

/// One request, answered once.
pub fn ask(backend: Arc<dyn PrintBackend>, request: Request) -> Job {
    Job::new(ID, move |out| async move {
        read(&backend, request, &out).await;
    })
}

/// The same request again and again, only while the panel is on screen (`Outbox::rest`).
pub fn poll(backend: Arc<dyn PrintBackend>, request: Request, every: Duration) -> Job {
    Job::new(ID, move |out| async move {
        out.when_shown().await;
        while read(&backend, request.clone(), &out).await {
            out.rest(every).await;
        }
    })
}

/// Runs the request off the thread of the task. `false` when the panel is gone and the job
/// should stop.
async fn read(backend: &Arc<dyn PrintBackend>, request: Request, out: &Outbox) -> bool {
    let backend = Arc::clone(backend);
    let Ok(reply) = spawn_blocking(move || run(backend.as_ref(), request)).await else {
        return false;
    };
    out.send::<Reply>(reply).await
}

#[cfg(test)]
mod tests;

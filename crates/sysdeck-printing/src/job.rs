//! The work on a task of its own: the socket of cupsd is not read on the thread that draws, and
//! the blocking client runs where blocking is allowed.

use std::{future::Future, sync::Arc, time::Duration};

use futures_util::StreamExt;
use sysdeck_core::printing_service::{JobsChangedStream, PrintingProxy};

use sysdeck_panel::{Job, Outbox};
use tokio::{task::spawn_blocking, time::timeout};
use zbus::Connection;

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

/// The longest the queue goes unread while the panel is on screen, signal or no signal: it is
/// what notices a service that started after the panel, and a signal that was missed.
pub const FOLLOW_EVERY: Duration = Duration::from_secs(30);

/// Reads the queue when the service says it changed (`JobsChanged` carries nothing, so each
/// signal is one read), and at least every [`FOLLOW_EVERY`], only while the panel is on screen.
pub fn follow(backend: Arc<dyn PrintBackend>) -> Job {
    follow_on(backend, async { Connection::session().await.ok() })
}

/// The same on the connection that `connect` gives; without one there are no signals and the
/// queue is read by the clock alone.
pub(crate) fn follow_on(
    backend: Arc<dyn PrintBackend>,
    connect: impl Future<Output = Option<Connection>> + Send + 'static,
) -> Job {
    Job::new(ID, move |out| async move {
        out.when_shown().await;
        let connection = connect.await;
        let mut changes = match &connection {
            Some(connection) => signals(connection).await,
            None => None,
        };
        while read(&backend, Request::Jobs, &out).await {
            match changes.as_mut() {
                Some(changes) => {
                    let _ = timeout(FOLLOW_EVERY, changes.next()).await;
                    out.when_shown().await;
                }
                None => out.rest(FOLLOW_EVERY).await,
            }
        }
    })
}

async fn signals(connection: &Connection) -> Option<JobsChangedStream> {
    PrintingProxy::new(connection)
        .await
        .ok()?
        .receive_jobs_changed()
        .await
        .ok()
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

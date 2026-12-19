//! The work on a task of its own: the socket of cupsd is not read on the thread that draws, and
//! the blocking client runs where blocking is allowed.

use std::{future::Future, sync::Arc, time::Duration};

use futures_util::{
    StreamExt,
    future::{Either, select},
};
use sysdeck_core::printing_service::{JobsChangedStream, PrintersChangedStream, PrintingProxy};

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

/// Reads what the service says changed (`JobsChanged` and `PrintersChanged` carry nothing, so
/// each signal is one read of what it is about), and both at least every [`FOLLOW_EVERY`], only
/// while the panel is on screen.
pub fn follow(backend: Arc<dyn PrintBackend>) -> Job {
    follow_on(backend, async { Connection::session().await.ok() })
}

/// What a wait for the service ended in.
enum Heard {
    Jobs,
    Printers,
    /// Nothing came in time: everything is read.
    Quiet,
    /// The signals ended.
    Ended,
}

/// The same on the connection that `connect` gives; without one there are no signals and
/// everything is read by the clock alone.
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
        let mut wanted = vec![Request::Jobs, Request::Printers];
        loop {
            for request in wanted {
                if !read(&backend, request, &out).await {
                    return;
                }
            }
            wanted = match changes.as_mut() {
                Some((jobs, printers)) => {
                    let heard = listen(jobs, printers).await;
                    out.when_shown().await;
                    match heard {
                        Heard::Jobs => vec![Request::Jobs],
                        Heard::Printers => vec![Request::Printers],
                        Heard::Quiet => vec![Request::Jobs, Request::Printers],
                        Heard::Ended => {
                            // A stream that ended would answer at once for ever: the clock it is.
                            changes = None;
                            vec![Request::Jobs, Request::Printers]
                        }
                    }
                }
                None => {
                    out.rest(FOLLOW_EVERY).await;
                    vec![Request::Jobs, Request::Printers]
                }
            };
        }
    })
}

/// Waits for a signal of the service, for at most [`FOLLOW_EVERY`].
async fn listen(jobs: &mut JobsChangedStream, printers: &mut PrintersChangedStream) -> Heard {
    let first = select(Box::pin(jobs.next()), Box::pin(printers.next()));
    match timeout(FOLLOW_EVERY, first).await {
        Ok(Either::Left((Some(_), _))) => Heard::Jobs,
        Ok(Either::Right((Some(_), _))) => Heard::Printers,
        Err(_) => Heard::Quiet,
        Ok(_) => Heard::Ended,
    }
}

async fn signals(connection: &Connection) -> Option<(JobsChangedStream, PrintersChangedStream)> {
    let proxy = PrintingProxy::new(connection).await.ok()?;
    Some((
        proxy.receive_jobs_changed().await.ok()?,
        proxy.receive_printers_changed().await.ok()?,
    ))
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

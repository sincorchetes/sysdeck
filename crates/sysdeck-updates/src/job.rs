//! The job that talks to PackageKit for the panel.
//!
//! It reads when it is asked to, never on a timer: the list of updates changes when the package
//! manager's lists are refreshed or a change is made, and both are asked for here. A change runs
//! while the job still listens, so it can be cancelled; the panel sends nothing else meanwhile.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use sysdeck_packagekit::{Daemon, Error, Event, Exit, Finished, Package, PackageId, UpdateDetail};
use sysdeck_packagekit_view::follow;
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{ID, model::Update, source::Source};

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// What the daemon is and the updates it has.
    Read,
    /// Have the package manager read its repositories again, then read the updates.
    Refresh,
    /// What one update is about.
    Detail(PackageId),
    /// What updating these would do.
    Plan(Vec<PackageId>),
    /// Update these, and read the updates again.
    Apply(Vec<PackageId>),
    /// Stop what is being done.
    Cancel,
}

/// What is being done that takes a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Update,
    Refresh,
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Daemon(Result<Daemon, Error>),
    Updates(Result<Vec<Update>, Error>),
    Detail {
        id: PackageId,
        result: Result<Option<UpdateDetail>, Error>,
    },
    Plan {
        ids: Vec<PackageId>,
        result: Result<Vec<Package>, Error>,
    },
    Event(Event),
    Done {
        work: Work,
        result: Result<Finished, Error>,
    },
}

/// The job, to be started once. It ends when the panel (the sender) or the UI is gone.
pub fn job(source: Arc<dyn Source>, requests: mpsc::Receiver<Request>) -> Job {
    Job::new(ID, move |out| run(source, requests, out))
}

pub async fn run(source: Arc<dyn Source>, mut requests: mpsc::Receiver<Request>, out: Outbox) {
    while let Some(request) = requests.recv().await {
        if !handle(&source, request, &mut requests, &out).await {
            return;
        }
    }
}

async fn handle(
    source: &Arc<dyn Source>,
    request: Request,
    requests: &mut mpsc::Receiver<Request>,
    out: &Outbox,
) -> bool {
    match request {
        Request::Read => read(source, out).await,
        Request::Detail(id) => {
            let result = source.detail(id.clone()).await;
            out.send(Message::Detail { id, result }).await
        }
        Request::Plan(ids) => {
            let result = source.plan(ids.clone()).await;
            out.send(Message::Plan { ids, result }).await
        }
        Request::Refresh => change(source, Work::Refresh, vec![], requests, out).await,
        Request::Apply(ids) => change(source, Work::Update, ids, requests, out).await,
        // Nothing is being done.
        Request::Cancel => true,
    }
}

/// The daemon, and, if it is there, its updates.
async fn read(source: &Arc<dyn Source>, out: &Outbox) -> bool {
    let daemon = source.daemon().await;
    let there = daemon.is_ok();
    if !out.send(Message::Daemon(daemon)).await {
        return false;
    }
    // Without the daemon there is nothing to ask.
    !there || out.send(Message::Updates(source.updates().await)).await
}

/// Makes the change, says how it ended and then reads the updates again.
async fn change(
    source: &Arc<dyn Source>,
    work: Work,
    ids: Vec<PackageId>,
    requests: &mut mpsc::Receiver<Request>,
    out: &Outbox,
) -> bool {
    let doer = Arc::clone(source);
    let start = move |options| match work {
        Work::Update => Box::pin(async move { doer.apply(ids, options).await }) as BoxFuture<_>,
        Work::Refresh => Box::pin(async move { doer.refresh(options).await }),
    };
    let Some(result) = follow(start, requests, &Request::Cancel, out, Message::Event).await else {
        return false;
    };
    let changed = matches!(&result, Ok(f) if f.exit == Exit::Success);
    if !out.send(Message::Done { work, result }).await {
        return false;
    }
    // What changed is read at once instead of waiting for someone to ask.
    !changed || out.send(Message::Updates(source.updates().await)).await
}

#[cfg(test)]
mod tests;

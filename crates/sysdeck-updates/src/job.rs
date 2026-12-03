//! The job that talks to PackageKit for the panel.
//!
//! It reads when it is asked to, never on a timer: the list of updates changes when the package
//! manager's lists are refreshed or a change is made, and both are asked for here. A change runs
//! while the job still listens, so it can be cancelled; the panel sends nothing else meanwhile.

use std::sync::Arc;

use sysdeck_packagekit::{Collected, Daemon, Error, Exit, Options, Package, PackageId, Progress};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::{Notify, mpsc};

use crate::{ID, model::Update, source::Source};

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// What the daemon is and the updates it has.
    Read,
    /// Have the package manager read its repositories again, then read the updates.
    Refresh,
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

/// How a change ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub exit: Exit,
    /// What PackageKit said went wrong, in its words.
    pub error: Option<String>,
}

impl Finished {
    fn of(collected: Collected) -> Self {
        Self {
            exit: collected.exit,
            error: collected.error.map(|(_, words)| words),
        }
    }
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Daemon(Result<Daemon, Error>),
    Updates(Result<Vec<Update>, Error>),
    Plan {
        ids: Vec<PackageId>,
        result: Result<Vec<Package>, Error>,
    },
    Progress(Progress),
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

/// Makes a change from a key press (so polkit may ask), telling the progress and listening for a
/// cancel, and then reads the updates again.
async fn change(
    source: &Arc<dyn Source>,
    work: Work,
    ids: Vec<PackageId>,
    requests: &mut mpsc::Receiver<Request>,
    out: &Outbox,
) -> bool {
    let cancel = Arc::new(Notify::new());
    let (progress, mut told) = mpsc::unbounded_channel();
    let options = Options {
        interactive: true,
        progress: Some(progress),
        cancel: Some(Arc::clone(&cancel)),
    };
    let mut doing = match work {
        Work::Update => source.apply(ids, options),
        Work::Refresh => source.refresh(options),
    };
    let result = loop {
        tokio::select! {
            done = &mut doing => break done,
            Some(progress) = told.recv() => {
                if !out.send(Message::Progress(progress)).await {
                    return false;
                }
            }
            request = requests.recv() => match request {
                Some(Request::Cancel) => cancel.notify_one(),
                Some(_) => {}
                None => return false,
            },
        }
    };
    drop(doing);
    // What was told before it ended, which the select may not have got to.
    while let Ok(progress) = told.try_recv() {
        if !out.send(Message::Progress(progress)).await {
            return false;
        }
    }
    let result = result.map(Finished::of);
    let changed = matches!(&result, Ok(f) if f.exit == Exit::Success);
    if !out.send(Message::Done { work, result }).await {
        return false;
    }
    // What changed is read at once instead of waiting for someone to ask.
    !changed || out.send(Message::Updates(source.updates().await)).await
}

#[cfg(test)]
mod tests;

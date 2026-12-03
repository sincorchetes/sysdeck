//! The job that talks to PackageKit for the panel. It reads only when it is asked to, and a
//! change runs while it still listens, so it can be cancelled.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use sysdeck_packagekit::{Change, Daemon, Error, Event, Finished, Package, PackageId};
use sysdeck_packagekit_view::follow;
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    source::{About, Query, Source},
};

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Daemon,
    List(Query),
    About(PackageId),
    Plan(Change),
    Apply(Change),
    /// Stop what is being done.
    Cancel,
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Daemon(Result<Daemon, Error>),
    List {
        query: Query,
        result: Result<Vec<Package>, Error>,
    },
    About {
        id: PackageId,
        result: Result<About, Error>,
    },
    Plan {
        change: Change,
        result: Result<Vec<Package>, Error>,
    },
    Event(Event),
    Done(Result<Finished, Error>),
}

/// The job, to be started once. It ends when the panel (the sender) or the UI is gone.
pub fn job(source: Arc<dyn Source>, requests: mpsc::Receiver<Request>) -> Job {
    Job::new(ID, move |out| run(source, requests, out))
}

pub async fn run(source: Arc<dyn Source>, mut requests: mpsc::Receiver<Request>, out: Outbox) {
    while let Some(request) = requests.recv().await {
        let message = match request {
            Request::Daemon => Message::Daemon(source.daemon().await),
            Request::List(query) => Message::List {
                result: source.list(query.clone()).await,
                query,
            },
            Request::About(id) => Message::About {
                result: source.about(id.clone()).await,
                id,
            },
            Request::Plan(change) => Message::Plan {
                result: source.plan(change.clone()).await,
                change,
            },
            Request::Apply(change) => {
                let doer = Arc::clone(&source);
                let start = move |options| {
                    Box::pin(async move { doer.apply(change, options).await }) as BoxFuture<_>
                };
                let told = Message::Event;
                match follow(start, &mut requests, &Request::Cancel, &out, told).await {
                    Some(result) => Message::Done(result),
                    None => return,
                }
            }
            // Nothing is being done.
            Request::Cancel => continue,
        };
        if !out.send(message).await {
            return;
        }
    }
}

#[cfg(test)]
mod tests;

//! The job that talks to PackageKit for the panel. It reads only when it is asked to, and a
//! change runs while it still listens, so it can be cancelled.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use sysdeck_core::repository::{Key, apt::Entry, edit::Section};
use sysdeck_packagekit::{Daemon, Details, Error, Event, Finished, Package, PackageId, Repo};
use sysdeck_packagekit_view::follow;
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    act::Act,
    source::{About, Query, Source},
};

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Daemon,
    List(Query),
    About(PackageId),
    Repos,
    AptRepos,
    /// What a package file says it is.
    File(String),
    Key(String),
    Section(String),
    Plan(Act),
    Apply(Act),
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
        act: Act,
        result: Result<Vec<Package>, Error>,
    },
    Repos(Result<Vec<Repo>, Error>),
    AptRepos(Vec<Entry>),
    File {
        path: String,
        result: Result<(Option<PackageId>, Details), Error>,
    },
    Key(Result<Key, String>),
    Section {
        id: String,
        result: Result<Section, String>,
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
            Request::Repos => Message::Repos(source.repos().await),
            Request::AptRepos => Message::AptRepos(source.apt().await),
            Request::File(path) => Message::File {
                result: source.file(path.clone()).await,
                path,
            },
            Request::Key(from) => Message::Key(source.key(from).await),
            Request::Section(id) => Message::Section {
                result: source.section(id.clone()).await,
                id,
            },
            Request::Plan(act) => Message::Plan {
                result: source.plan(act.clone()).await,
                act,
            },
            Request::Apply(act) => {
                let doer = Arc::clone(&source);
                let start = move |options| {
                    Box::pin(async move { doer.apply(act, options).await }) as BoxFuture<_>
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

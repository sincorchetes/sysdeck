//! The job that reads the machine each time the panel asks, and changes the mode of SELinux when
//! the user confirmed it.

use std::sync::Arc;

use sysdeck_core::security::mac::{Mac, Status};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    event::Event,
    journal::{Source, Trouble},
    switch::Switch,
};

/// What the panel asks of the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Read,
    /// Has SELinux enforce (or only log); `seen` is the mode the user was looking at.
    SetMode {
        enforcing: bool,
        seen: bool,
    },
}

/// What the job answers.
#[derive(Debug)]
pub enum Message {
    Read(Reading),
    /// The change was done, or why not. A reading follows it either way.
    Done(Result<(), String>),
}

#[derive(Debug)]
pub struct Reading {
    pub status: Status,
    /// Left empty when the machine has no access control: there is nothing to look for.
    pub events: Result<Vec<Event>, Trouble>,
}

/// The job, to be started once. It ends when the panel or the UI is gone. A reading is done on a
/// thread of its own, as it blocks.
pub fn job(
    source: Arc<dyn Source>,
    switch: Arc<dyn Switch>,
    requests: mpsc::Receiver<Request>,
) -> Job {
    Job::new(ID, move |out| run(source, switch, requests, out))
}

async fn run(
    source: Arc<dyn Source>,
    switch: Arc<dyn Switch>,
    mut requests: mpsc::Receiver<Request>,
    out: Outbox,
) {
    while let Some(request) = requests.recv().await {
        if let Request::SetMode { enforcing, seen } = request
            && !out
                .send(Message::Done(switch.set(enforcing, seen).await))
                .await
        {
            return;
        }
        if !out
            .send(Message::Read(read_on_a_thread(&source).await))
            .await
        {
            return;
        }
    }
}

async fn read_on_a_thread(source: &Arc<dyn Source>) -> Reading {
    let source = Arc::clone(source);
    tokio::task::spawn_blocking(move || read(source.as_ref()))
        .await
        .unwrap_or_else(|_| Reading {
            status: Status::default(),
            events: Err(Trouble::Other("the reading stopped".into())),
        })
}

fn read(source: &dyn Source) -> Reading {
    let status = source.status();
    let events = if status.mac == Mac::None {
        Ok(vec![])
    } else {
        source.events()
    };
    Reading { status, events }
}

#[cfg(test)]
pub(crate) mod tests;

//! The job that reads the machine each time the panel asks, and changes the mode of SELinux when
//! the user confirmed it.

use std::sync::Arc;

use sysdeck_core::security::mac::{Boolean, Mac, Status};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;

use crate::{
    ID,
    event::Event,
    journal::{Source, Trouble},
    switch::Switch,
};

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Read,
    /// Has SELinux enforce (or only log); `seen` is the mode the user was looking at.
    SetMode {
        enforcing: bool,
        seen: bool,
    },
    /// Turns a boolean of the policy on or off; `seen` is the value the user was looking at.
    SetBoolean {
        name: String,
        value: bool,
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
    /// The booleans of the SELinux policy; none where it does not run.
    pub booleans: Vec<Boolean>,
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
        if let Some(answer) = change(&*switch, &request).await
            && !out.send(Message::Done(answer)).await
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

/// What the service answers to a request that changes something; a request to read changes nothing.
async fn change(switch: &dyn Switch, request: &Request) -> Option<Result<(), String>> {
    match request {
        Request::Read => None,
        Request::SetMode { enforcing, seen } => Some(switch.set(*enforcing, *seen).await),
        Request::SetBoolean { name, value, seen } => {
            Some(switch.set_boolean(name, *value, *seen).await)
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
            booleans: vec![],
        })
}

fn read(source: &dyn Source) -> Reading {
    let status = source.status();
    let events = if status.mac == Mac::None {
        Ok(vec![])
    } else {
        source.events()
    };
    let booleans = match status.mac {
        Mac::SeLinux { .. } => source.booleans(),
        _ => vec![],
    };
    Reading {
        status,
        events,
        booleans,
    }
}

#[cfg(test)]
pub(crate) mod tests;

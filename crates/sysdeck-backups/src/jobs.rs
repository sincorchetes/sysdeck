//! The work on a task of its own: the bus is never asked on the thread that draws.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sysdeck_panel::Job;

use crate::{
    ID,
    client::BackupsClient,
    model::{Delivered, Entry, Failure, Listing, Pin, Snapshot},
    state::Command,
};

/// What a task tells the panel. A folder and a restore say which ones they are for, so that the
/// answer to something that is not on screen any more is known for what it is.
pub enum Reply {
    Snapshots(Result<Listing<Snapshot>, Failure>),
    Tree {
        snapshot: String,
        path: String,
        read: Result<Listing<Entry>, Failure>,
    },
    Restored {
        pin: Pin,
        read: Result<Delivered, Failure>,
    },
    /// A second has gone by while a restore goes, so that its time is redrawn.
    Tick,
}

pub fn run(client: Arc<dyn BackupsClient>, command: Command) -> Job {
    Job::new(ID, move |out| async move {
        let reply = match command {
            Command::Snapshots => Reply::Snapshots(client.snapshots().await),
            Command::Tree { snapshot, path } => {
                let read = client.tree(&snapshot, &path).await;
                Reply::Tree {
                    snapshot,
                    path,
                    read,
                }
            }
            Command::Restore(pin) => {
                let read = client.restore(&pin).await;
                Reply::Restored { pin, read }
            }
        };
        out.send(reply).await;
    })
}

/// Marks the seconds of a restore while `live` is up.
pub fn tick(live: Arc<AtomicBool>) -> Job {
    Job::new(ID, move |out| async move {
        while live.load(Ordering::SeqCst) {
            out.rest(Duration::from_secs(1)).await;
            if !live.load(Ordering::SeqCst) || !out.send(Reply::Tick).await {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests;

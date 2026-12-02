//! Writing a change to the file, on a task of its own: the disk is not touched on the thread
//! that draws.

use sysdeck_core::config::Store;
use sysdeck_panel::Job;
use tokio::task;

use crate::{ID, model::Change};

/// What the job tells the panel: whether the change was written.
#[derive(Debug)]
pub struct Saved(pub Result<(), String>);

pub fn save(store: Store, change: Change) -> Job {
    Job::new(ID, move |out| async move {
        let written = task::spawn_blocking(move || store.update(|c| change.apply(c))).await;
        let result = match written {
            Ok(done) => done.map_err(|e| e.to_string()),
            Err(error) => Err(error.to_string()),
        };
        out.send(Saved(result)).await;
    })
}

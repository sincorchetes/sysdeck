//! The work on a task of its own: the disk is not read on the thread that draws.

use sysdeck_mimeapps::Dirs;
use sysdeck_panel::Job;
use tokio::task::spawn_blocking;

use crate::{
    ID,
    work::{Reply, Request, run},
};

pub fn ask(dirs: Dirs, request: Request) -> Job {
    Job::new(ID, move |out| async move {
        let Ok(reply) = spawn_blocking(move || run(&dirs, request)).await else {
            return;
        };
        out.send::<Reply>(reply).await;
    })
}

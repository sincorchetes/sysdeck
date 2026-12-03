//! The job that reads the machine when the panel is first shown, and again when asked.
//!
//! A reading is a few small files, so it runs on a blocking task and never on the thread that
//! draws. Nothing here changes while sysdeck runs, but the kernel can be changed under it by
//! hot-plugging a CPU or by a mitigation being turned on, so `r` reads again.

use std::path::PathBuf;

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task};

use crate::{ID, model::Info, read};

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Info(Info),
}

/// The job, to be started once. It reads now, and again for each request that comes, and ends
/// when the panel (the sender) or the UI is gone.
pub fn job(requests: mpsc::Receiver<()>) -> Job {
    Job::new(ID, move |out| watch("/".into(), requests, out))
}

/// Reads the machine under `root` (`/` on a real one), and again for every request.
pub async fn watch(root: PathBuf, mut requests: mpsc::Receiver<()>, out: Outbox) {
    loop {
        let here = root.clone();
        let Ok(info) = task::spawn_blocking(move || read::read(&here)).await else {
            return;
        };
        if !out.send(Message::Info(info)).await {
            return;
        }
        if requests.recv().await.is_none() {
            return;
        }
    }
}

#[cfg(test)]
mod tests;

//! The job that reads the machine when the panel is first shown, and again when asked, and that
//! asks kernel.org about the releases of Linux when the user presses the key for it.
//!
//! A reading is a few small files, so it runs on a blocking task and never on the thread that
//! draws. Nothing here changes while sysdeck runs, but the kernel can be changed under it by
//! hot-plugging a CPU or by a mitigation being turned on, so `r` reads again. The network is
//! only touched for a `Request::Kernel`, which only a key press makes (see `fetch`).

use std::{path::PathBuf, sync::Arc};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task};

use crate::{
    ID,
    fetch::{Fetch, Http},
    kernel_org::{self, Release},
    model::Info,
    read,
};

/// What the panel asks of the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Read the machine again.
    Read,
    /// Ask kernel.org for the releases of Linux.
    Kernel,
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Info(Info),
    /// The releases of kernel.org, or why there are none.
    Kernel(Result<Vec<Release>, String>),
}

/// The job, to be started once. It reads now, and does each request that comes, and ends when
/// the panel (the sender) or the UI is gone.
pub fn job(requests: mpsc::Receiver<Request>) -> Job {
    Job::new(ID, move |out| {
        watch(
            "/".into(),
            home(),
            Arc::new(Http::kernel_org()),
            requests,
            out,
        )
    })
}

/// The home of the user, if the environment gives one that is a full path.
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
}

/// Reads the machine under `root` (`/` on a real one) and answers the requests.
pub async fn watch(
    root: PathBuf,
    home: Option<PathBuf>,
    fetch: Arc<dyn Fetch>,
    mut requests: mpsc::Receiver<Request>,
    out: Outbox,
) {
    loop {
        let (here, user) = (root.clone(), home.clone());
        let Ok(info) = task::spawn_blocking(move || read::read(&here, user.as_deref())).await
        else {
            return;
        };
        if !out.send(Message::Info(info)).await {
            return;
        }
        loop {
            match requests.recv().await {
                None => return,
                Some(Request::Read) => break,
                Some(Request::Kernel) => {
                    let source = Arc::clone(&fetch);
                    let answer = task::spawn_blocking(move || {
                        source.get().and_then(|b| kernel_org::parse(&b))
                    })
                    .await
                    .unwrap_or_else(|_| Err("the request could not be made".to_owned()));
                    if !out.send(Message::Kernel(answer)).await {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

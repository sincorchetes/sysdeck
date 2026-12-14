//! The job that reads the journal for the panel.
//!
//! Reading a big journal takes a while, so every read runs on a blocking task, never on the thread
//! that draws. Each request carries a number, and what comes back carries the same one, so an answer
//! to a filter that was changed since is dropped by the panel. While following, the job asks every
//! second for what was written after the last entry it has shown.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task};

use crate::{
    ID, export,
    journal::{Disk, Source},
    model::{Entry, Filter, Page, Position, Trouble},
};

/// How often the journal is asked for what is new while following.
pub const FOLLOW: Duration = Duration::from_secs(1);

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// The newest entries that pass the filter, and from then on the new ones if `follow`.
    Load {
        generation: u64,
        filter: Filter,
        follow: bool,
    },
    /// The entries older than `before`.
    Older {
        generation: u64,
        filter: Filter,
        before: Position,
    },
    /// Follow or stop following what `Load` showed.
    Follow(bool),
    /// The units that wrote under the boot, priority and time of the filter, for the picker.
    Units(Filter),
    /// Write everything that passes the filter to a new file.
    Export { filter: Filter, path: PathBuf },
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Page {
        generation: u64,
        page: Page,
        /// It was asked for as older than what is shown.
        older: bool,
    },
    /// What was written since the last one shown.
    Tail {
        generation: u64,
        entries: Vec<Entry>,
    },
    Trouble {
        generation: u64,
        trouble: Trouble,
    },
    /// The units the journal has, by name; empty if it could not be read.
    Units(Vec<String>),
    /// Where it was written and how much, or why not.
    Exported(Result<Exported, String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    pub path: String,
    pub lines: usize,
    pub cut: bool,
}

/// What is being followed.
struct Following {
    generation: u64,
    filter: Filter,
    /// The last entry shown, to ask for what comes after it.
    after: Option<Position>,
    on: bool,
}

/// The job, to be started once. It ends when the panel (the sender) or the UI is gone.
pub fn job(requests: mpsc::Receiver<Request>) -> Job {
    Job::new(ID, move |out| {
        watch(Arc::new(Disk::system()), requests, out, FOLLOW)
    })
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

/// Does what is asked, and follows while it is asked to.
pub async fn watch(
    source: Arc<dyn Source>,
    mut requests: mpsc::Receiver<Request>,
    out: Outbox,
    every: Duration,
) {
    let mut following: Option<Following> = None;
    let mut tick = tokio::time::interval(every);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            request = requests.recv() => {
                let Some(request) = request else { return };
                if !handle(&source, request, &mut following, &out).await {
                    return;
                }
            }
            _ = out.tick(&mut tick), if following.as_ref().is_some_and(|f| f.on) => {
                if !poll(&source, &mut following, &out).await {
                    return;
                }
            }
        }
    }
}

/// Runs a read of the journal on a blocking task.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Trouble> + Send + 'static,
) -> Result<T, Trouble> {
    task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(Trouble::Other("the read of the journal stopped".to_owned())))
}

async fn handle(
    source: &Arc<dyn Source>,
    request: Request,
    following: &mut Option<Following>,
    out: &Outbox,
) -> bool {
    match request {
        Request::Follow(on) => {
            if let Some(f) = following {
                f.on = on;
            }
            true
        }
        Request::Units(filter) => {
            let reader = Arc::clone(source);
            let units = blocking(move || reader.units(&filter, now()))
                .await
                .unwrap_or_default();
            out.send(Message::Units(units)).await
        }
        Request::Export { filter, path } => {
            let reader = Arc::clone(source);
            let result = task::spawn_blocking(move || export_to(reader.as_ref(), &filter, &path))
                .await
                .unwrap_or_else(|_| Err("the export stopped".to_owned()));
            out.send(Message::Exported(result)).await
        }
        Request::Load {
            generation,
            filter,
            follow,
        } => {
            let (reader, asked) = (Arc::clone(source), filter.clone());
            let result = blocking(move || reader.newest(&asked, now())).await;
            let after = result
                .as_ref()
                .ok()
                .and_then(|p| p.entries.last().map(|e| e.position.clone()));
            *following = Some(Following {
                generation,
                filter,
                after,
                on: follow,
            });
            report(out, generation, result, false).await
        }
        Request::Older {
            generation,
            filter,
            before,
        } => {
            let reader = Arc::clone(source);
            let result = blocking(move || reader.older(&filter, &before, now())).await;
            report(out, generation, result, true).await
        }
    }
}

fn export_to(source: &dyn Source, filter: &Filter, path: &Path) -> Result<Exported, String> {
    let read = source.lines(filter, now()).map_err(|t| t.to_string())?;
    export::write(path, &read.lines).map_err(|e| e.to_string())?;
    Ok(Exported {
        path: path.display().to_string(),
        lines: read.lines.len(),
        cut: read.cut,
    })
}

async fn report(out: &Outbox, generation: u64, result: Result<Page, Trouble>, older: bool) -> bool {
    let message = match result {
        Ok(page) => Message::Page {
            generation,
            page,
            older,
        },
        Err(trouble) => Message::Trouble {
            generation,
            trouble,
        },
    };
    out.send(message).await
}

/// Asks for what was written after the last entry shown. A failure is not told: the next second
/// asks again.
async fn poll(source: &Arc<dyn Source>, following: &mut Option<Following>, out: &Outbox) -> bool {
    let Some(f) = following.as_mut() else {
        return true;
    };
    let (reader, filter, after) = (Arc::clone(source), f.filter.clone(), f.after.clone());
    let entries = blocking(move || match after {
        Some(after) => reader.after(&filter, &after),
        // Nothing was shown yet: whatever there is now is new.
        None => reader.newest(&filter, now()).map(|p| p.entries),
    })
    .await
    .unwrap_or_default();
    let Some(last) = entries.last() else {
        return true;
    };
    f.after = Some(last.position.clone());
    out.send(Message::Tail {
        generation: f.generation,
        entries,
    })
    .await
}

#[cfg(test)]
mod tests;

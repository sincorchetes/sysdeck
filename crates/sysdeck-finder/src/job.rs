//! The job of the panel: it holds the index, searches it, looks again at a path before it is offered,
//! and starts a pass when asked.
//!
//! The index is held here and not in the panel, so that a search over a million names runs on a blocking
//! task and never on the thread that draws. Requests are taken in batches and **only the last search of a
//! batch is made**: typing faster than the search answers does not queue work that nobody will read.
//! The index is read again when its file changes (a pass of the timer), and for ten minutes after "scan
//! now" the file is looked at every second, to show the new index as soon as the pass ends.

use std::fs::{self, FileType};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures_util::future::BoxFuture;
use sysdeck_core::dbus::ZbusSystemd;
use sysdeck_finder_index::{
    Error, FILE_NAME, Index, Kind, Plan, Query, is_valid_path, load, search,
};
use sysdeck_panel::{Job, Outbox};
use tokio::sync::mpsc;
use tokio::{task, time};

use crate::ID;
use crate::model::{IndexState, Row, Summary, Then, Verdict};

/// The unit that makes a pass (`packaging/user/`).
pub const UNIT: &str = "sysdeck-finder-scan.service";
/// How often the file is looked at while a pass that was asked for runs.
const POLL: Duration = Duration::from_secs(1);
/// Ten minutes of that.
const MOST_POLLS: u32 = 600;

/// What the panel asks of the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Search {
        seq: u64,
        text: String,
    },
    /// Look again at this path, relative to the home, which the index said was of this kind.
    Check {
        path: String,
        kind: Kind,
        then: Then,
    },
    /// Start a pass now.
    Scan,
}

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Index(IndexState),
    /// The answer to the search number `seq`.
    Results {
        seq: u64,
        rows: Vec<Row>,
    },
    /// What was found looking again: the full path, if it is to be offered.
    Checked {
        absolute: String,
        verdict: Verdict,
        then: Then,
    },
    ScanStarted(Result<(), String>),
}

/// What starts a pass, so that the panel is tried without systemd.
pub trait Scanner: Send + Sync + 'static {
    fn start(&self) -> BoxFuture<'_, Result<(), String>>;
}

/// The user manager of systemd, on the session bus.
pub struct Systemd;

impl Scanner for Systemd {
    fn start(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async {
            let manager = ZbusSystemd::session().await.map_err(|e| e.to_string())?;
            manager.start(UNIT, false).await.map_err(|e| e.to_string())
        })
    }
}

/// The index that is held, and when its file was written.
#[derive(Default)]
struct Held {
    index: Option<Arc<Index>>,
    modified: Option<SystemTime>,
}

pub fn job(
    requests: mpsc::Receiver<Request>,
    place: Option<Plan>,
    scanner: Arc<dyn Scanner>,
) -> Job {
    Job::new(ID, move |out| watch(place, scanner, requests, out))
}

async fn watch(
    place: Option<Plan>,
    scanner: Arc<dyn Scanner>,
    mut requests: mpsc::Receiver<Request>,
    out: Outbox,
) {
    let Some(plan) = place else {
        if out.send(Message::Index(IndexState::NoHome)).await {
            while requests.recv().await.is_some() {}
        }
        return;
    };
    let mut held = Held::default();
    if !reload(&plan.folder, &mut held, &out).await {
        return;
    }
    let (mut watching, mut polls) = (false, 0_u32);
    loop {
        let first = if watching {
            tokio::select! {
                request = requests.recv() => request,
                () = time::sleep(POLL) => {
                    polls += 1;
                    if modified(&plan.folder) != held.modified {
                        if !reload(&plan.folder, &mut held, &out).await {
                            return;
                        }
                        watching = false;
                    } else if polls >= MOST_POLLS {
                        watching = false;
                    }
                    continue;
                }
            }
        } else {
            requests.recv().await
        };
        let Some(first) = first else { return };
        let mut batch = vec![first];
        while let Ok(more) = requests.try_recv() {
            batch.push(more);
        }
        for request in coalesced(batch) {
            match request {
                Request::Search { seq, text } => {
                    if modified(&plan.folder) != held.modified
                        && !reload(&plan.folder, &mut held, &out).await
                    {
                        return;
                    }
                    let index = held.index.clone();
                    let rows = task::spawn_blocking(move || {
                        index.map_or_else(Vec::new, |index| rows_for(&index, &text))
                    })
                    .await;
                    let Ok(rows) = rows else { return };
                    if !out.send(Message::Results { seq, rows }).await {
                        return;
                    }
                }
                Request::Check { path, kind, then } => {
                    let home = plan.home.clone();
                    let checked =
                        task::spawn_blocking(move || look_again(&home, &path, kind)).await;
                    let Ok((absolute, verdict)) = checked else {
                        return;
                    };
                    let checked = Message::Checked {
                        absolute,
                        verdict,
                        then,
                    };
                    if !out.send(checked).await {
                        return;
                    }
                }
                Request::Scan => {
                    let started = scanner.start().await;
                    let went = started.is_ok();
                    if !out.send(Message::ScanStarted(started)).await {
                        return;
                    }
                    (watching, polls) = (went, 0);
                }
            }
        }
    }
}

/// Of a batch, everything but all the searches that a later one makes useless.
fn coalesced(batch: Vec<Request>) -> Vec<Request> {
    let is_search = |request: &Request| matches!(request, Request::Search { .. });
    let last = batch.iter().rposition(is_search);
    batch
        .into_iter()
        .enumerate()
        .filter(|(at, request)| !is_search(request) || Some(*at) == last)
        .map(|(_, request)| request)
        .collect()
}

/// When the file of the index was written, if there is one.
fn modified(folder: &Path) -> Option<SystemTime> {
    fs::metadata(folder.join(FILE_NAME))
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// Reads the index on a blocking task, keeps it, and says what it found. `false` if the job is to end.
async fn reload(folder: &Path, held: &mut Held, out: &Outbox) -> bool {
    let (folder, taken) = (folder.to_owned(), std::mem::take(held));
    let read = task::spawn_blocking(move || {
        let mut held = taken;
        let state = read_index(&folder, &mut held);
        (held, state)
    })
    .await;
    let Ok((now, state)) = read else { return false };
    *held = now;
    out.send(Message::Index(state)).await
}

fn read_index(folder: &Path, held: &mut Held) -> IndexState {
    held.modified = modified(folder);
    match load(&folder.join(FILE_NAME)) {
        Ok(index) => {
            let state = IndexState::Ready(Summary::of(&index));
            held.index = Some(Arc::new(index));
            state
        }
        Err(error) => {
            held.index = None;
            match error {
                Error::Missing => IndexState::Missing,
                other => IndexState::Unreadable(other.to_string()),
            }
        }
    }
}

/// The best results of a question; one that cannot be asked has none.
fn rows_for(index: &Index, text: &str) -> Vec<Row> {
    let Ok(query) = Query::parse(text) else {
        return Vec::new();
    };
    search(index, &query)
        .into_iter()
        .map(|hit| Row {
            path: hit.entry.path.clone(),
            kind: hit.entry.kind,
        })
        .collect()
}

/// Looks at `path` (from the home) as it is **now**, without following a link: the index is only a
/// hint, and a path is offered only if it is still there and still what the index said. Returns the full
/// path too.
fn look_again(home: &Path, path: &str, kind: Kind) -> (String, Verdict) {
    let absolute: PathBuf = home.join(path);
    let shown = absolute.to_string_lossy().into_owned();
    if !is_valid_path(path) {
        return (shown, Verdict::Gone);
    }
    let verdict = match fs::symlink_metadata(&absolute) {
        Ok(metadata) if kind_of(metadata.file_type()) == kind => Verdict::Present,
        Ok(_) => Verdict::Changed,
        Err(_) => Verdict::Gone,
    };
    (shown, verdict)
}

fn kind_of(file_type: FileType) -> Kind {
    if file_type.is_dir() {
        Kind::Directory
    } else if file_type.is_file() {
        Kind::File
    } else {
        Kind::Other
    }
}

#[cfg(test)]
mod scan_tests;
#[cfg(test)]
mod tests;

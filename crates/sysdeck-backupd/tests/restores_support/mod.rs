//! A class on a socket of a test, and the requests the tests of the client of the restore make.

#![allow(dead_code, clippy::unwrap_used)]

use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{
    Kind, Progress, RestoreCounts, RestoreFailure, RestoreRequest, Restorer, SnapshotRow,
    Snapshots, Tree, TreeRequest, TreeRow, serve_restore,
};
use sysdeck_backupd::restores::{Cancel, Told};
use sysdeck_testutil::TempDir;

struct Fake {
    delay: Duration,
    seen: Arc<Mutex<Vec<String>>>,
    answer: Result<(), RestoreFailure>,
}

impl Restorer for Fake {
    fn restore(
        &mut self,
        request: &RestoreRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("restore {}", request.path));
        thread::sleep(self.delay);
        self.answer.map(|()| RestoreCounts {
            files: 3,
            bytes: 9,
            ..RestoreCounts::default()
        })
    }

    fn snapshots(&mut self) -> Result<Snapshots, RestoreFailure> {
        self.seen.lock().unwrap().push("snapshots".into());
        self.answer.map(|()| Snapshots {
            rows: vec![SnapshotRow {
                id: "a".repeat(64),
                time: 1_800_000_000,
                host: "a host".into(),
                path: "/home".into(),
                paths: 1,
            }],
            truncated: false,
        })
    }

    fn tree(&mut self, request: &TreeRequest) -> Result<Tree, RestoreFailure> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("tree {}", request.path));
        self.answer.map(|()| Tree {
            rows: vec![TreeRow {
                kind: Kind::File,
                size: 5,
                id: Some("c".repeat(64)),
                name: "a b".into(),
            }],
            truncated: false,
            hidden: 0,
        })
    }
}

pub struct Class {
    _dir: TempDir,
    pub socket: std::path::PathBuf,
    pub seen: Arc<Mutex<Vec<String>>>,
    pub gave_up: Arc<AtomicBool>,
}

/// A class on a socket that serves `connections` connections and then ends.
pub fn class(delay: Duration, answer: Result<(), RestoreFailure>, connections: usize) -> Class {
    let dir = TempDir::new("restores");
    let socket = dir.path().join("restore.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let (seen, gave_up) = (
        Arc::new(Mutex::new(Vec::new())),
        Arc::new(AtomicBool::new(false)),
    );
    let (log, flag) = (Arc::clone(&seen), Arc::clone(&gave_up));
    thread::spawn(move || {
        for stream in listener.incoming().take(connections).flatten() {
            let mut fake = Fake {
                delay,
                seen: Arc::clone(&log),
                answer,
            };
            let flag = Arc::clone(&flag);
            thread::spawn(move || {
                let _ = serve_restore(&stream, &mut fake, move || {
                    flag.store(true, Ordering::SeqCst)
                });
            });
        }
    });
    Class {
        _dir: dir,
        socket,
        seen,
        gave_up,
    }
}

/// Nobody stops it.
pub fn never() -> Cancel {
    Arc::default()
}

/// Nobody listens to the progress.
pub fn quiet() -> Told {
    Arc::new(|_| {})
}

pub fn request() -> RestoreRequest {
    RestoreRequest {
        run: RunId::new(7),
        snapshot: "a".repeat(64),
        id: "b".repeat(64),
        uid: 1000,
        gid: 100,
        path: "/my docs".into(),
    }
}

pub fn tree_request() -> TreeRequest {
    TreeRequest {
        snapshot: "a".repeat(64),
        path: "/my docs".into(),
    }
}

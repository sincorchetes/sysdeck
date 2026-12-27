//! What the tests of the restore on a private bus share: the class as a machine, and the service on the bus.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, Details, testing::Scripted};
use sysdeck_backup_wire::{
    Kind, Progress, RestoreCounts, RestoreRequest, SnapshotRow, Snapshots, Tree, TreeRequest,
    TreeRow,
};
use sysdeck_backupd::{
    restore_parts::People,
    restore_service::RestoreService,
    restores::{Answer, Cancel, Restores, Told},
    runs::Unreachable,
};
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_PATH};
use sysdeck_testutil::PrivateBus;
use tokio::sync::Notify;
use zbus::Connection;

#[derive(Clone, Default)]
pub struct Lines(pub Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

/// The class, as the test wants it to answer.
#[derive(Clone)]
pub struct Machine {
    pub restore: Answer<RestoreCounts>,
    pub seen: Arc<Mutex<Vec<RestoreRequest>>>,
    pub asked_for_lists: Arc<Mutex<Vec<String>>>,
    /// If it is there, a restore waits for it, and says that it has begun.
    pub hold: Option<(Arc<Notify>, Arc<Notify>)>,
    /// What it says it has written before it ends.
    pub progress: Vec<Progress>,
    /// How many restores were told to stop while they were held.
    pub cancelled: Arc<AtomicUsize>,
    /// How long the class takes to be gone after it was told to stop.
    pub linger: std::time::Duration,
    /// A class that breaks the task that asks it.
    pub explode: bool,
    /// A class that was told to stop and does not say that it is gone.
    pub unconfirmed: bool,
}

impl Machine {
    pub fn new() -> Self {
        Self {
            restore: Ok(Ok(RestoreCounts {
                files: 3,
                bytes: 9,
                ..RestoreCounts::default()
            })),
            seen: Arc::default(),
            asked_for_lists: Arc::default(),
            hold: None,
            progress: Vec::new(),
            cancelled: Arc::default(),
            linger: std::time::Duration::ZERO,
            explode: false,
            unconfirmed: false,
        }
    }
}

impl Restores for Machine {
    async fn snapshots(&self) -> Answer<Snapshots> {
        self.asked_for_lists
            .lock()
            .unwrap()
            .push("snapshots".into());
        Ok(Ok(Snapshots {
            rows: vec![SnapshotRow {
                id: "a".repeat(64),
                time: 5,
                host: "h".into(),
                path: "/home".into(),
                paths: 1,
            }],
            truncated: true,
        }))
    }

    async fn tree(&self, request: &TreeRequest) -> Answer<Tree> {
        self.asked_for_lists
            .lock()
            .unwrap()
            .push(format!("tree {}", request.path));
        Ok(Ok(Tree {
            rows: vec![TreeRow {
                kind: Kind::Folder,
                size: 0,
                id: Some("c".repeat(64)),
                name: "a b".into(),
            }],
            truncated: false,
            hidden: 2,
        }))
    }

    async fn restore(
        &self,
        request: &RestoreRequest,
        told: Told,
        cancel: Cancel,
    ) -> Answer<RestoreCounts> {
        self.seen.lock().unwrap().push(request.clone());
        assert!(!self.explode, "the class breaks the task");
        for so_far in &self.progress {
            told(*so_far);
        }
        if let Some((begun, release)) = &self.hold {
            begun.notify_one();
            tokio::select! {
                () = release.notified() => {}
                () = cancel.notified() => {
                    self.cancelled.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(self.linger).await;
                    if self.unconfirmed {
                        return Ok(Err(sysdeck_backup_wire::RestoreFailure::Failed));
                    }
                    return Err(Unreachable);
                }
            }
        }
        self.restore
    }
}

pub static RUNS: AtomicU64 = AtomicU64::new(0x100);

/// How many runs the tests that must make none were asked for.
pub static WANTED: AtomicU64 = AtomicU64::new(0);

pub fn a_run_that_nobody_wanted() -> Option<u64> {
    WANTED.fetch_add(1, Ordering::SeqCst);
    None
}

pub fn next_run() -> Option<u64> {
    Some(RUNS.fetch_add(1, Ordering::SeqCst))
}

/// The user of this process, and any group: the person that the bus will say is asking.
pub fn this_user() -> (u32, People) {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let uid: u32 = status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap();
    (
        uid,
        People {
            uids: uid..uid + 1,
            gids: 0..u32::MAX,
        },
    )
}

pub struct Rig {
    pub _bus: PrivateBus,
    pub _server: Connection,
    pub client: Connection,
    pub machine: Machine,
    pub questions: Arc<Mutex<Vec<(String, String, bool)>>>,
    pub told: Arc<Mutex<Vec<Details>>>,
    pub lines: Lines,
    pub uid: u32,
}

pub async fn rig(machine: Machine, answer: Result<(), AuthError>, people: Option<People>) -> Rig {
    built(machine, answer, people, next_run).await
}

/// A rig whose source of runs counts that it was asked, for the tests of what must make none.
pub async fn rig_that_counts(
    machine: Machine,
    answer: Result<(), AuthError>,
    people: Option<People>,
) -> Rig {
    built(machine, answer, people, a_run_that_nobody_wanted).await
}

pub async fn built(
    machine: Machine,
    answer: Result<(), AuthError>,
    people: Option<People>,
    run: fn() -> Option<u64>,
) -> Rig {
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let polkit = Scripted::new(answer);
    let questions = polkit.asked.clone();
    let told = polkit.told.clone();
    let (uid, mine) = this_user();
    let service = RestoreService::new(machine.clone(), polkit, lines.clone())
        .with_people(people.unwrap_or(mine))
        .with_run(run);
    let server = bus
        .builder()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        _bus: bus,
        _server: server,
        client,
        machine,
        questions,
        told,
        lines,
        uid,
    }
}

/// A call to the restore on the bus; the body is a tuple.
macro_rules! call {
    ($rig:expr, $method:expr, $body:expr) => {
        $rig.client
            .call_method(
                Some(::sysdeck_core::backups::BACKUPS_NAME),
                ::sysdeck_core::backups::BACKUPS_PATH,
                Some(::sysdeck_core::backups::BACKUPS_RESTORE_INTERFACE),
                $method,
                &$body,
            )
            .await
    };
}

/// The name of the error of the bus, or what came back.
pub fn error_name(called: zbus::Result<zbus::Message>) -> String {
    match called {
        Ok(_) => "no error".to_owned(),
        Err(zbus::Error::MethodError(name, _, _)) => name.to_string(),
        Err(other) => format!("{other:?}"),
    }
}

pub fn asked(rig: &Rig) -> Vec<(String, bool)> {
    rig.questions
        .lock()
        .unwrap()
        .iter()
        .map(|(_, a, i)| (a.clone(), *i))
        .collect()
}

pub const SNAP: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const ID: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

mod followed;
#[allow(unused_imports)]
pub use followed::{Status, cancel, restore, start, status, until};

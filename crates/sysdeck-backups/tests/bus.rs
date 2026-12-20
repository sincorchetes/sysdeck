//! The client against the real service of the restore on a private bus, with the class as a machine
//! of the test: what the panel reads and sends is what the service takes and gives back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, testing::Scripted};
use sysdeck_backup_wire::{
    Kind as WireKind, RestoreCounts, RestoreFailure, RestoreRequest, SnapshotRow, Snapshots, Tree,
    TreeRequest, TreeRow,
};
use sysdeck_backupd::{
    restore_parts::People,
    restore_service::RestoreService,
    restores::{Answer, Cancel, Restores, Told},
};
use sysdeck_backups::{BackupsClient, DbusClient, Failure, Kind, Pin};
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_PATH, BACKUPS_RESTORE_ROOT};
use sysdeck_testutil::PrivateBus;

struct Quiet;

impl Journal for Quiet {
    fn note(&self, _line: &str) {}
}

#[derive(Clone)]
struct Machine {
    restore: Answer<RestoreCounts>,
    seen: Arc<Mutex<Vec<RestoreRequest>>>,
}

impl Restores for Machine {
    async fn snapshots(&self) -> Answer<Snapshots> {
        Ok(Ok(Snapshots {
            rows: vec![SnapshotRow {
                id: "a".repeat(64),
                time: 1_700_000_000,
                host: "thehost".into(),
                path: "/data".into(),
                paths: 2,
            }],
            truncated: true,
        }))
    }

    async fn tree(&self, _request: &TreeRequest) -> Answer<Tree> {
        Ok(Ok(Tree {
            rows: vec![
                TreeRow {
                    kind: WireKind::Folder,
                    size: 0,
                    id: Some("c".repeat(64)),
                    name: "my docs".into(),
                },
                TreeRow {
                    kind: WireKind::Special,
                    size: 0,
                    id: None,
                    name: "pipe".into(),
                },
            ],
            truncated: false,
            hidden: 3,
        }))
    }

    async fn restore(&self, request: &RestoreRequest, _: Told, _: Cancel) -> Answer<RestoreCounts> {
        self.seen.lock().unwrap().push(request.clone());
        self.restore
    }
}

fn uid() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap()
}

fn next_run() -> Option<u64> {
    Some(0xab)
}

async fn client(
    restore: Answer<RestoreCounts>,
    polkit: Result<(), AuthError>,
) -> (PrivateBus, zbus::Connection, DbusClient, Machine) {
    let machine = Machine {
        restore,
        seen: Arc::default(),
    };
    let people = People {
        uids: uid()..uid() + 1,
        gids: 0..u32::MAX,
    };
    let service = RestoreService::new(machine.clone(), Scripted::new(polkit), Quiet)
        .with_people(people)
        .with_run(next_run);
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, service)
        .build()
        .await
        .unwrap();
    let connection = bus.connect().await;
    (bus, server, DbusClient::over(connection), machine)
}

fn pin() -> Pin {
    Pin {
        snapshot: "a".repeat(64),
        path: "/my docs".into(),
        id: "c".repeat(64),
        name: "my docs".into(),
    }
}

fn counts() -> RestoreCounts {
    RestoreCounts {
        folders: 2,
        files: 5,
        bytes: 77,
        links_skipped: 1,
        names_refused: 2,
        ..RestoreCounts::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lists_and_the_restore_come_through_the_real_service() {
    let (_bus, _server, client, machine) = client(Ok(Ok(counts())), Ok(())).await;
    let snapshots = client.snapshots().await.unwrap();
    assert_eq!(snapshots.rows.len(), 1);
    let first = &snapshots.rows[0];
    assert_eq!(
        (first.host.as_str(), first.source.as_str(), first.paths),
        ("thehost", "/data", 2)
    );
    assert!(snapshots.truncated);
    let tree = client.tree(&"a".repeat(64), "/").await.unwrap();
    assert_eq!(
        (tree.rows[0].kind, tree.rows[0].name.as_str()),
        (Kind::Folder, "my docs")
    );
    assert!(tree.rows[0].restorable() && !tree.rows[1].restorable());
    assert_eq!(tree.hidden, 3);
    let delivered = client.restore(&pin()).await.unwrap();
    assert_eq!(
        (delivered.folders, delivered.files, delivered.bytes),
        (2, 5, 77)
    );
    assert_eq!(delivered.adjusted, 3);
    assert_eq!(
        delivered.folder,
        format!("{BACKUPS_RESTORE_ROOT}/{}/{:016x}", uid(), 0xab)
    );
    let seen = machine.seen.lock().unwrap().clone();
    assert_eq!(
        (seen[0].path.as_str(), seen[0].id.as_str()),
        ("/my docs", "c".repeat(64).as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn each_word_of_the_class_arrives_as_its_failure() {
    for (word, failure) in [
        (RestoreFailure::Changed, Failure::Changed),
        (RestoreFailure::Missing, Failure::Missing),
        (RestoreFailure::Limit, Failure::Limit),
        (RestoreFailure::NoSpace, Failure::NoSpace),
        (RestoreFailure::Busy, Failure::Busy),
        (RestoreFailure::Failed, Failure::Failed),
        (RestoreFailure::Refused, Failure::Refused),
    ] {
        let (_bus, _server, client, _machine) = client(Ok(Err(word)), Ok(())).await;
        assert_eq!(client.restore(&pin()).await.unwrap_err(), failure);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_is_not_there_is_unavailable() {
    let unreachable = Err(sysdeck_backupd::runs::Unreachable);
    let (_bus, _server, client, _machine) = client(unreachable, Ok(())).await;
    assert_eq!(
        client.restore(&pin()).await.unwrap_err(),
        Failure::Unavailable
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_polkit_refuses_is_denied_and_a_request_that_does_not_fit_is_refused() {
    let (_bus, _server, client, machine) =
        client(Ok(Ok(counts())), Err(AuthError::NotAuthorized)).await;
    assert_eq!(client.snapshots().await.unwrap_err(), Failure::Denied);
    assert_eq!(client.restore(&pin()).await.unwrap_err(), Failure::Denied);
    assert!(machine.seen.lock().unwrap().is_empty());
    let (_bus, _server, client, _machine) = client_ok().await;
    let bad = Pin {
        path: "relative".into(),
        ..pin()
    };
    assert_eq!(client.restore(&bad).await.unwrap_err(), Failure::Refused);
}

async fn client_ok() -> (PrivateBus, zbus::Connection, DbusClient, Machine) {
    client(Ok(Ok(counts())), Ok(())).await
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_on_the_bus_is_unavailable() {
    let bus = PrivateBus::start();
    let client = DbusClient::over(bus.connect().await);
    assert_eq!(client.snapshots().await.unwrap_err(), Failure::Unavailable);
}

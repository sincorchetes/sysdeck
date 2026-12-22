//! The status of the copies through the real service of the runs on a private bus: what the panel
//! asks for and reads is what the service says.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, testing::Scripted};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_backups::{BackupsClient, DbusClient, Failure};
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_PATH};
use sysdeck_testutil::PrivateBus;

struct Quiet;

impl Journal for Quiet {
    fn note(&self, _line: &str) {}
}

/// What the runs behind `Status` say: the list, the calendar and the runs that a crash left.
struct Said;

impl sysdeck_backupd::runs::Runs for Said {
    async fn volumes(&self) -> Result<Vec<String>, Unreachable> {
        Ok(vec!["vg0/data".into(), "vg0/home".into()])
    }
    async fn start(
        &self,
        _: &sysdeck_backup_wire::CycleRequest,
    ) -> Result<sysdeck_backup_wire::Beginning, Unreachable> {
        Err(Unreachable)
    }
    async fn sweep(&self) -> Result<String, Unreachable> {
        Err(Unreachable)
    }
    async fn calendar(&self) -> Vec<String> {
        vec![
            "calendar vg0/data state=current late=no ok=1700000000 failed=- last=1700000000 next=3600"
                .into(),
            "calendar vg0/home state=offline late=43200 ok=1699000000 failed=- last=1700000100 next=now"
                .into(),
        ]
    }
    async fn summary(&self) -> sysdeck_core::backups::summary::Summary {
        sysdeck_core::backups::summary::Summary::default()
    }
    async fn runs(&self) -> Vec<String> {
        vec!["run 00000000000000ab left".into()]
    }
}

async fn status_world(polkit: Result<(), AuthError>) -> (PrivateBus, zbus::Connection, DbusClient) {
    let service = sysdeck_backupd::service::BackupsService::new(Said, Scripted::new(polkit), Quiet);
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, service)
        .build()
        .await
        .unwrap();
    let connection = bus.connect().await;
    (bus, server, DbusClient::over(connection))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_status_of_the_real_service_is_read_as_rows() {
    let (_bus, _server, client) = status_world(Ok(())).await;
    let lines = client.report().await.unwrap();
    let report = sysdeck_backups::parse_status(&lines);
    assert_eq!(report.rows.len(), 2, "{lines:?}");
    let home = report.rows[1].calendar.unwrap();
    assert_eq!(
        (home.standing, home.late, home.next),
        (
            sysdeck_backups::Standing::Offline,
            Some(43_200),
            Some(sysdeck_backups::Next::Now)
        )
    );
    assert_eq!(report.runs.left, 1);
    assert_eq!(report.ignored, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_status_asks_polkit_and_says_when_it_is_refused() {
    let (_bus, _server, client) = status_world(Err(AuthError::NotAuthorized)).await;
    assert_eq!(client.report().await.unwrap_err(), Failure::Denied);
}

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";

/// The runs that begin: they say which request they were given.
#[derive(Clone, Default)]
struct Begins(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl sysdeck_backupd::runs::Runs for Begins {
    async fn volumes(&self) -> Result<Vec<String>, Unreachable> {
        Ok(vec![
            "vg0/data".into(),
            "zfs:tank/home".into(),
            format!("btrfs:{FS}/@home"),
        ])
    }
    async fn start(
        &self,
        request: &sysdeck_backup_wire::CycleRequest,
    ) -> Result<sysdeck_backup_wire::Beginning, Unreachable> {
        self.0.lock().unwrap().push(request.encode());
        Ok(sysdeck_backup_wire::Beginning::Began(
            sysdeck_backup_snap::RunId::new(0xab),
        ))
    }
    async fn sweep(&self) -> Result<String, Unreachable> {
        Err(Unreachable)
    }
    async fn calendar(&self) -> Vec<String> {
        vec![]
    }
    async fn summary(&self) -> sysdeck_core::backups::summary::Summary {
        sysdeck_core::backups::summary::Summary::default()
    }
    async fn runs(&self) -> Vec<String> {
        vec![]
    }
}

async fn run_world(
    polkit: Result<(), AuthError>,
) -> (PrivateBus, zbus::Connection, DbusClient, Begins) {
    let begins = Begins::default();
    let service =
        sysdeck_backupd::service::BackupsService::new(begins.clone(), Scripted::new(polkit), Quiet);
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, service)
        .build()
        .await
        .unwrap();
    let connection = bus.connect().await;
    (bus, server, DbusClient::over(connection), begins)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_of_a_volume_and_of_a_dataset_is_asked_with_the_one_method_of_the_service() {
    let (_bus, _server, client, begins) = run_world(Ok(())).await;
    assert_eq!(
        client.run_now("vg0/data").await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        client.run_now("zfs:tank/home").await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        client.run_now(&format!("btrfs:{FS}/@home")).await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(
        *begins.0.lock().unwrap(),
        [
            "cycle vg=vg0 lv=data\n".to_owned(),
            "cycle source=zfs:tank/home\n".to_owned(),
            format!("cycle source=btrfs:{FS}/@home\n"),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_service_refuses_is_said_and_no_run_is_asked() {
    let (_bus, _server, client, begins) = run_world(Err(AuthError::NotAuthorized)).await;
    assert_eq!(
        client.run_now("vg0/data").await.unwrap_err(),
        Failure::Denied
    );
    let (_bus, _server, client, begins_ok) = run_world(Ok(())).await;
    let other = format!("btrfs:{FS}/@other");
    for not_listed in ["zfs:tank/other", "vg0/other", other.as_str()] {
        assert!(client.run_now(not_listed).await.is_err(), "{not_listed}");
    }
    assert!(client.run_now("not a source").await.is_err());
    assert!(begins.0.lock().unwrap().is_empty() && begins_ok.0.lock().unwrap().is_empty());
}

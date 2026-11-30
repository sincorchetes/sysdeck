//! Integration test: the cgroup job against two fake `org.freedesktop.systemd1`, one on a
//! private "system" bus and one on a private "session" bus.

use std::time::Duration;

use sysdeck_panel::{Outbox, Update};
use sysdeck_tasks::{ID, Message, job};
use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};
use zbus::{Connection, OwnedObjectPath, interface};

const ROOT: &str = "/org/freedesktop/systemd1";
const WAIT: Duration = Duration::from_secs(5);
const EVERY: Duration = Duration::from_millis(20);

type Listed = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

/// A systemd with one slice, whose path under `unit/` is `leaf`.
struct FakeManager(&'static str, &'static str);

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn list_units(&self) -> Vec<Listed> {
        let path = |p: String| OwnedObjectPath::try_from(p).unwrap();
        vec![(
            self.0.into(),
            String::new(),
            "loaded".into(),
            "active".into(),
            "active".into(),
            String::new(),
            path(format!("{ROOT}/unit/{}", self.1)),
            0,
            String::new(),
            path("/".into()),
        )]
    }
}

struct FakeSlice(&'static str, u64);

#[interface(name = "org.freedesktop.systemd1.Slice")]
impl FakeSlice {
    #[zbus(property, name = "ControlGroup")]
    fn cgroup(&self) -> String {
        self.0.into()
    }
    #[zbus(property, name = "MemoryCurrent")]
    fn memory(&self) -> u64 {
        self.1
    }
}

/// A systemd on its own bus with the slice `name` at `cgroup`.
async fn systemd(
    bus: &PrivateBus,
    name: &'static str,
    cgroup: &'static str,
    memory: u64,
) -> Connection {
    bus.builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager(name, "slice"))
        .serve_at(format!("{ROOT}/unit/slice"), FakeSlice(cgroup, memory))
        .build()
        .await
        .unwrap()
}

async fn next_reading(rx: &mut mpsc::Receiver<Update>) -> Result<job::CgroupReading, String> {
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    let Message::Cgroups(result) = *update
        .message
        .downcast::<Message>()
        .expect("a tasks message")
    else {
        panic!("the cgroup job sent something else");
    };
    result
}

#[tokio::test(flavor = "multi_thread")]
async fn the_units_of_both_systemds_come_in_one_reading() {
    let system_bus = PrivateBus::start();
    let session_bus = PrivateBus::start();
    let _system = systemd(&system_bus, "user.slice", "/user.slice", 100).await;
    let _session = systemd(&session_bus, "app.slice", "/user.slice/app.slice", 40).await;
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_cgroups(
        system_bus.connect().await,
        Some(session_bus.connect().await),
        Outbox::new(ID, tx),
        EVERY,
    ));

    let reading = next_reading(&mut rx).await.unwrap();

    assert!(reading.user_manager);
    let cgroups: Vec<_> = reading.units.iter().map(|u| u.cgroup.as_str()).collect();
    assert_eq!(cgroups, ["/user.slice", "/user.slice/app.slice"]);
    assert_eq!(reading.units[1].memory_bytes, Some(40));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_session_the_system_units_are_read_and_it_is_said() {
    let system_bus = PrivateBus::start();
    let _system = systemd(&system_bus, "user.slice", "/user.slice", 100).await;
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_cgroups(
        system_bus.connect().await,
        None,
        Outbox::new(ID, tx),
        EVERY,
    ));

    let reading = next_reading(&mut rx).await.unwrap();

    assert!(!reading.user_manager);
    assert_eq!(reading.units.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_systemd_that_does_not_answer_is_not_an_error() {
    let system_bus = PrivateBus::start();
    let session_bus = PrivateBus::start(); // nobody owns org.freedesktop.systemd1
    let _system = systemd(&system_bus, "user.slice", "/user.slice", 100).await;
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_cgroups(
        system_bus.connect().await,
        Some(session_bus.connect().await),
        Outbox::new(ID, tx),
        EVERY,
    ));

    let reading = next_reading(&mut rx).await.unwrap();

    assert!(!reading.user_manager);
    assert_eq!(reading.units.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_system_systemd_is_reported_and_reading_goes_on() {
    let system_bus = PrivateBus::start(); // nobody owns org.freedesktop.systemd1
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch_cgroups(
        system_bus.connect().await,
        None,
        Outbox::new(ID, tx),
        EVERY,
    ));

    assert!(next_reading(&mut rx).await.is_err());
    assert!(next_reading(&mut rx).await.is_err(), "it tries again");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_stops_when_the_ui_is_gone() {
    let system_bus = PrivateBus::start();
    let _system = systemd(&system_bus, "user.slice", "/user.slice", 100).await;
    let (tx, mut rx) = mpsc::channel(16);
    let task = tokio::spawn(job::watch_cgroups(
        system_bus.connect().await,
        None,
        Outbox::new(ID, tx),
        EVERY,
    ));

    next_reading(&mut rx).await.unwrap();
    drop(rx);

    timeout(WAIT, task)
        .await
        .expect("the job did not stop")
        .unwrap();
}

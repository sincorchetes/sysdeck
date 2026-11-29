//! Integration test: the sampling job against a fake `org.freedesktop.systemd1` whose
//! service burns more CPU every time it is read.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use sysdeck_core::usage::UnitUsage;
use sysdeck_panel::{Outbox, Update};
use sysdeck_tasks::{ID, Message, job};
use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};
use zbus::{OwnedObjectPath, interface};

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

struct FakeManager;

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn list_units(&self) -> Vec<Listed> {
        let path = |p: &str| OwnedObjectPath::try_from(p.to_owned()).unwrap();
        vec![(
            "busy.service".into(),
            String::new(),
            "loaded".into(),
            "active".into(),
            "running".into(),
            String::new(),
            path(&format!("{ROOT}/unit/busy")),
            0,
            String::new(),
            path("/"),
        )]
    }
}

/// Adds 10 ms of CPU time on every read of `CPUUsageNSec`.
struct BusyService(AtomicU64);

#[interface(name = "org.freedesktop.systemd1.Service")]
impl BusyService {
    #[zbus(property, name = "CPUUsageNSec")]
    fn cpu(&self) -> u64 {
        self.0.fetch_add(10_000_000, Ordering::SeqCst)
    }
    #[zbus(property, name = "MemoryCurrent")]
    fn memory(&self) -> u64 {
        4096
    }
    #[zbus(property, name = "TasksCurrent")]
    fn tasks(&self) -> u64 {
        2
    }
    #[zbus(property, name = "IOReadBytes")]
    fn io_read(&self) -> u64 {
        u64::MAX
    }
    #[zbus(property, name = "IOWriteBytes")]
    fn io_write(&self) -> u64 {
        u64::MAX
    }
}

async fn next_usage(rx: &mut mpsc::Receiver<Update>) -> Result<Vec<UnitUsage>, String> {
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    let Message::Usage(result) = *update
        .message
        .downcast::<Message>()
        .expect("a tasks message")
    else {
        panic!("the usage job sent something else");
    };
    result
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_sample_has_no_cpu_percentage_and_the_next_one_does() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(format!("{ROOT}/unit/busy"), BusyService(AtomicU64::new(0)))
        .build()
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch(bus.connect().await, Outbox::new(ID, tx), EVERY));

    let first = next_usage(&mut rx).await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].name, "busy.service");
    assert_eq!(first[0].memory_bytes, Some(4096));
    assert_eq!(first[0].tasks, Some(2));
    assert_eq!(first[0].io_read_bytes, None);
    assert_eq!(first[0].cpu_percent, None);

    let second = next_usage(&mut rx).await.unwrap();
    assert!(second[0].cpu_percent.is_some_and(|p| p > 0.0), "{second:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_job_stops_when_the_ui_is_gone() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(format!("{ROOT}/unit/busy"), BusyService(AtomicU64::new(0)))
        .build()
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(16);
    let task = tokio::spawn(job::watch(bus.connect().await, Outbox::new(ID, tx), EVERY));

    next_usage(&mut rx).await.unwrap();
    drop(rx);
    timeout(WAIT, task)
        .await
        .expect("the job did not stop")
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_systemd_is_reported_and_sampling_goes_on() {
    let bus = PrivateBus::start(); // nobody owns org.freedesktop.systemd1
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(job::watch(bus.connect().await, Outbox::new(ID, tx), EVERY));

    assert!(next_usage(&mut rx).await.is_err());
    assert!(next_usage(&mut rx).await.is_err(), "it tries again");
}

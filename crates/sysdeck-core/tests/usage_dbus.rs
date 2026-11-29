//! Integration test: `ZbusSystemd::service_usage` against a fake
//! `org.freedesktop.systemd1` served on a private bus.

use sysdeck_core::dbus::ZbusSystemd;
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, interface};

const ROOT: &str = "/org/freedesktop/systemd1";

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

fn listed(name: &str, state: &str, leaf: &str) -> Listed {
    let path = |p: String| OwnedObjectPath::try_from(p).unwrap();
    (
        name.into(),
        String::new(),
        "loaded".into(),
        state.into(),
        "running".into(),
        String::new(),
        path(format!("{ROOT}/unit/{leaf}")),
        0,
        String::new(),
        path("/".into()),
    )
}

struct FakeManager;

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn list_units(&self) -> Vec<Listed> {
        vec![
            listed("busy.service", "active", "busy"),
            listed("bare.service", "active", "bare"),
            listed("stopped.service", "inactive", "stopped"),
            listed("sshd.socket", "active", "socket"),
            // Listed as active but gone by the time it is read.
            listed("gone.service", "active", "gone"),
        ]
    }
}

struct FakeService {
    cpu: u64,
    memory: u64,
    io_write: u64,
}

#[interface(name = "org.freedesktop.systemd1.Service")]
impl FakeService {
    #[zbus(property, name = "CPUUsageNSec")]
    fn cpu(&self) -> u64 {
        self.cpu
    }
    #[zbus(property, name = "MemoryCurrent")]
    fn memory(&self) -> u64 {
        self.memory
    }
    #[zbus(property, name = "TasksCurrent")]
    fn tasks(&self) -> u64 {
        7
    }
    #[zbus(property, name = "IOReadBytes")]
    fn io_read(&self) -> u64 {
        100
    }
    #[zbus(property, name = "IOWriteBytes")]
    fn io_write(&self) -> u64 {
        self.io_write
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_the_accounting_of_running_services_only() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(
            format!("{ROOT}/unit/busy"),
            FakeService {
                cpu: 2_000,
                memory: 4096,
                io_write: 300,
            },
        )
        .serve_at(
            format!("{ROOT}/unit/bare"),
            FakeService {
                cpu: u64::MAX,
                memory: u64::MAX,
                io_write: u64::MAX,
            },
        )
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);

    let mut got = client.service_usage().await.unwrap();
    got.sort_by(|a, b| a.name.cmp(&b.name));

    let names: Vec<_> = got.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["bare.service", "busy.service"]);
    let busy = &got[1];
    assert_eq!(busy.cpu_nsec, Some(2_000));
    assert_eq!(busy.memory_bytes, Some(4096));
    assert_eq!(busy.tasks, Some(7));
    assert_eq!(busy.io_read_bytes, Some(100));
    assert_eq!(busy.io_write_bytes, Some(300));
    let bare = &got[0];
    assert_eq!((bare.cpu_nsec, bare.memory_bytes), (None, None));
    assert_eq!(bare.io_write_bytes, None);
}

//! Integration test: `ZbusSystemd::service_usage` and `cgroup_usage` against a fake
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
            listed("session-1.scope", "active", "session"),
            listed("user.slice", "active", "user"),
            listed("ghost.slice", "inactive", "ghost"),
            // Active, but with no cgroup of its own.
            listed("empty.slice", "active", "empty"),
        ]
    }
}

struct FakeService {
    cgroup: &'static str,
    cpu: u64,
    memory: u64,
    io_write: u64,
    /// What `IPIngressBytes` says; the egress is twice that.
    ip_in: u64,
}

#[interface(name = "org.freedesktop.systemd1.Service")]
impl FakeService {
    #[zbus(property, name = "IPIngressBytes")]
    fn ip_in(&self) -> u64 {
        self.ip_in
    }
    #[zbus(property, name = "IPEgressBytes")]
    fn ip_out(&self) -> u64 {
        self.ip_in.saturating_mul(2)
    }
    #[zbus(property, name = "ControlGroup")]
    fn cgroup(&self) -> String {
        self.cgroup.into()
    }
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

/// A scope or a slice: they hold their accounting under their own interface name.
struct FakeGroup(&'static str);

#[interface(name = "org.freedesktop.systemd1.Scope")]
impl FakeGroup {
    #[zbus(property, name = "ControlGroup")]
    fn cgroup(&self) -> String {
        self.0.into()
    }
    #[zbus(property, name = "MemoryCurrent")]
    fn memory(&self) -> u64 {
        9000
    }
    #[zbus(property, name = "TasksCurrent")]
    fn tasks(&self) -> u64 {
        3
    }
}

struct FakeSlice(&'static str);

#[interface(name = "org.freedesktop.systemd1.Slice")]
impl FakeSlice {
    #[zbus(property, name = "ControlGroup")]
    fn cgroup(&self) -> String {
        self.0.into()
    }
    #[zbus(property, name = "MemoryCurrent")]
    fn memory(&self) -> u64 {
        12_000
    }
}

async fn client(bus: &PrivateBus) -> (zbus::Connection, ZbusSystemd) {
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(
            format!("{ROOT}/unit/busy"),
            FakeService {
                cgroup: "/system.slice/busy.service",
                cpu: 2_000,
                memory: 4096,
                io_write: 300,
                ip_in: 4096,
            },
        )
        .serve_at(
            format!("{ROOT}/unit/bare"),
            FakeService {
                cgroup: "",
                cpu: u64::MAX,
                memory: u64::MAX,
                io_write: u64::MAX,
                ip_in: u64::MAX,
            },
        )
        .serve_at(
            format!("{ROOT}/unit/session"),
            FakeGroup("/user.slice/session-1.scope"),
        )
        .serve_at(format!("{ROOT}/unit/user"), FakeSlice("/user.slice"))
        .serve_at(format!("{ROOT}/unit/empty"), FakeSlice(""))
        .build()
        .await
        .unwrap();
    (server, ZbusSystemd::new(bus.connect().await))
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_the_accounting_of_running_services_only() {
    let bus = PrivateBus::start();
    let (_server, client) = client(&bus).await;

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
    assert_eq!(
        (busy.ip_in_bytes, busy.ip_out_bytes),
        (Some(4096), Some(8192))
    );
    let bare = &got[0];
    assert_eq!((bare.cpu_nsec, bare.memory_bytes), (None, None));
    assert_eq!(bare.io_write_bytes, None);
    assert_eq!(
        (bare.ip_in_bytes, bare.ip_out_bytes),
        (None, None),
        "IP accounting is off"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cgroups_are_the_running_services_scopes_and_slices_that_have_one() {
    let bus = PrivateBus::start();
    let (_server, client) = client(&bus).await;

    let mut got = client.cgroup_usage().await.unwrap();
    got.sort_by(|a, b| a.name.cmp(&b.name));

    let names: Vec<_> = got.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(
        names,
        ["busy.service", "session-1.scope", "user.slice"],
        "no stopped unit, no socket, no cgroup-less one; bare.service has no ControlGroup"
    );
    let cgroups: Vec<_> = got.iter().map(|u| u.cgroup.as_str()).collect();
    assert_eq!(
        cgroups,
        [
            "/system.slice/busy.service",
            "/user.slice/session-1.scope",
            "/user.slice"
        ]
    );
    let scope = &got[1];
    assert_eq!((scope.memory_bytes, scope.tasks), (Some(9000), Some(3)));
    assert_eq!(got[2].memory_bytes, Some(12_000));
}

//! Integration test: scoring services from the properties a fake `org.freedesktop.systemd1`
//! serves on a private bus.

use std::fs;

use sysdeck_core::{
    dbus::ZbusSystemd,
    security::{Verdict, mac::Mac},
};
use sysdeck_testutil::{PrivateBus, TempDir};
use zbus::{OwnedObjectPath, interface};

const ROOT: &str = "/org/freedesktop/systemd1";

type Row = (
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

fn row(name: &str, path: &str) -> Row {
    let none = OwnedObjectPath::try_from("/").unwrap();
    let path = OwnedObjectPath::try_from(path).unwrap();
    let text = |s: &str| s.to_owned();
    (
        text(name),
        text(name),
        text("loaded"),
        text("active"),
        text("running"),
        String::new(),
        path,
        0,
        String::new(),
        none,
    )
}

struct FakeManager;

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn list_units(&self) -> Vec<Row> {
        vec![
            row("open.service", &format!("{ROOT}/unit/open")),
            row("shut.service", &format!("{ROOT}/unit/shut")),
            row("graphical.target", &format!("{ROOT}/unit/target")),
        ]
    }
}

/// A service with everything the audit reads either closed or open.
struct FakeService {
    closed: bool,
}

#[interface(name = "org.freedesktop.systemd1.Service")]
impl FakeService {
    #[zbus(property, name = "MainPID")]
    fn main_pid(&self) -> u32 {
        if self.closed { 200 } else { 100 }
    }

    #[zbus(property)]
    fn no_new_privileges(&self) -> bool {
        self.closed
    }

    #[zbus(property)]
    fn protect_system(&self) -> String {
        if self.closed { "strict" } else { "no" }.into()
    }

    #[zbus(property)]
    fn capability_bounding_set(&self) -> u64 {
        if self.closed { 0 } else { u64::MAX }
    }
    #[zbus(property)]
    fn restrict_namespaces(&self) -> u64 {
        if self.closed { 0 } else { u64::MAX }
    }

    #[zbus(property)]
    fn read_write_paths(&self) -> Vec<String> {
        vec![if self.closed { "/var/lib/x" } else { "/" }.into()]
    }

    #[zbus(property)]
    fn system_call_filter(&self) -> (bool, Vec<String>) {
        let names = if self.closed {
            vec!["@system-service".into()]
        } else {
            vec![]
        };
        (self.closed, names)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn services_are_scored_and_the_most_exposed_comes_first() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(format!("{ROOT}/unit/open"), FakeService { closed: false })
        .serve_at(format!("{ROOT}/unit/shut"), FakeService { closed: true })
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);

    let root = machine();
    let audit = client.audit_services(root.path()).await.unwrap();
    let reports = audit.reports;
    assert_eq!(audit.mac, Mac::AppArmor);

    let names: Vec<_> = reports.iter().map(|r| r.unit.as_str()).collect();
    assert_eq!(
        names,
        ["open.service", "shut.service"],
        "targets are left out"
    );
    assert_eq!(reports[0].verdict(), Verdict::Unsafe);
    assert_eq!(reports[1].verdict(), Verdict::Safe);
    // Four settings, the 11 system call groups of the filter, the paths, the namespaces and the confinement.
    assert_eq!(
        reports[0].known, 18,
        "only what the manager said is counted"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_manager_is_not_asked_to_bound_capabilities() {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(format!("{ROOT}/unit/open"), FakeService { closed: false })
        .serve_at(format!("{ROOT}/unit/shut"), FakeService { closed: true })
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new_user(bus.connect().await);

    let root = machine();
    let audit = client.audit_services(root.path()).await.unwrap();
    let open = &audit.reports[0];
    assert_eq!(open.unit, "open.service");
    // The system manager counted 18 for it: the bounding set is not one of them here.
    assert_eq!(open.known, 17);
    assert!(open.open.iter().all(|f| f.name != "CapabilityBoundingSet"));
}

/// A machine running AppArmor, where the main process of `open` is not confined and the one of
/// `shut` is.
///
/// A folder of its own for each test, removed with it: the tests of this file run at once, and
/// with one folder for all of them one took the tree away while another read it.
fn machine() -> TempDir {
    let root = TempDir::new("audit");
    for (path, text) in [
        ("sys/kernel/security/lsm", "capability,apparmor"),
        ("proc/100/attr/current", "unconfined"),
        ("proc/200/attr/current", "/usr/bin/shut (enforce)"),
    ] {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

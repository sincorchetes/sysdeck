//! Integration test: scoring services from the properties a fake `org.freedesktop.systemd1`
//! serves on a private bus.

use sysdeck_core::{dbus::ZbusSystemd, security::Verdict};
use sysdeck_testutil::PrivateBus;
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

    let reports = client.audit_services().await.unwrap();

    let names: Vec<_> = reports.iter().map(|r| r.unit.as_str()).collect();
    assert_eq!(
        names,
        ["open.service", "shut.service"],
        "targets are left out"
    );
    assert_eq!(reports[0].verdict(), Verdict::Unsafe);
    assert_eq!(reports[1].verdict(), Verdict::Safe);
    assert_eq!(reports[0].known, 4, "only what the manager said is counted");
}

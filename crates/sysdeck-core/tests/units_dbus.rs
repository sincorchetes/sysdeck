//! Integration test: listing services and timers and changing enablement, against a fake
//! `org.freedesktop.systemd1` on a private bus.

use std::sync::{Arc, Mutex};

use sysdeck_core::{
    dbus::{UnitError, ZbusSystemd},
    units::Enablement,
};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, fdo, interface, message::Flags, message::Header};

const ROOT: &str = "/org/freedesktop/systemd1";
const TIMER_PATH: &str = "/org/freedesktop/systemd1/unit/fstrim_2etimer";

type Calls = Arc<Mutex<Vec<(String, String, bool)>>>;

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

fn row(name: &str, active: &str, path: &str) -> Row {
    let none = OwnedObjectPath::try_from("/").unwrap();
    (
        name.into(),
        format!("The {name}"),
        "loaded".into(),
        active.into(),
        "running".into(),
        String::new(),
        OwnedObjectPath::try_from(path).unwrap(),
        0,
        String::new(),
        none,
    )
}

struct FakeManager(Calls);

impl FakeManager {
    fn note(&self, method: &str, names: &[String], header: &Header<'_>) {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        self.0
            .lock()
            .unwrap()
            .push((method.into(), names.join(","), interactive));
    }

    fn verdict(names: &[String]) -> fdo::Result<()> {
        if names.iter().any(|n| n == "readonly.service") {
            Err(fdo::Error::Failed("Read-only file system".into()))
        } else {
            Ok(())
        }
    }
}

type Change = (String, String, String);

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn list_units(&self) -> Vec<Row> {
        vec![
            row(
                "sshd.service",
                "active",
                "/org/freedesktop/systemd1/unit/sshd_2eservice",
            ),
            row(
                "broken.service",
                "failed",
                "/org/freedesktop/systemd1/unit/broken_2eservice",
            ),
            row("fstrim.timer", "active", TIMER_PATH),
            row(
                "graphical.target",
                "active",
                "/org/freedesktop/systemd1/unit/graphical_2etarget",
            ),
            row(
                "multi-user.target",
                "active",
                "/org/freedesktop/systemd1/unit/multi_2duser_2etarget",
            ),
            row("bad name.service", "active", "/x"),
        ]
    }

    fn get_default_target(&self) -> String {
        "graphical.target".into()
    }

    fn list_unit_files(&self) -> Vec<(String, String)> {
        vec![
            ("/etc/systemd/system/sshd.service".into(), "enabled".into()),
            (
                "/usr/lib/systemd/system/cups.service".into(),
                "disabled".into(),
            ),
        ]
    }

    fn enable_unit_files(
        &self,
        names: Vec<String>,
        _runtime: bool,
        _force: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<(bool, Vec<Change>)> {
        self.note("EnableUnitFiles", &names, &header);
        Self::verdict(&names).map(|()| (true, vec![]))
    }

    fn disable_unit_files(
        &self,
        names: Vec<String>,
        _runtime: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<Change>> {
        self.note("DisableUnitFiles", &names, &header);
        Self::verdict(&names).map(|()| vec![])
    }

    fn mask_unit_files(
        &self,
        names: Vec<String>,
        _runtime: bool,
        _force: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<Change>> {
        self.note("MaskUnitFiles", &names, &header);
        Self::verdict(&names).map(|()| vec![])
    }

    fn unmask_unit_files(
        &self,
        names: Vec<String>,
        _runtime: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<Change>> {
        self.note("UnmaskUnitFiles", &names, &header);
        Self::verdict(&names).map(|()| vec![])
    }

    fn load_unit(&self, name: String) -> OwnedObjectPath {
        let leaf = if name.starts_with("bad") {
            "bad"
        } else {
            "good"
        };
        OwnedObjectPath::try_from(format!("/org/freedesktop/systemd1/unit/{leaf}")).unwrap()
    }

    fn reload(&self, #[zbus(header)] header: Header<'_>) {
        self.note("Reload", &[], &header);
    }
}

struct FakeTimer;

#[interface(name = "org.freedesktop.systemd1.Timer")]
impl FakeTimer {
    #[zbus(property, name = "NextElapseUSecRealtime")]
    fn next(&self) -> u64 {
        2_000_000
    }

    #[zbus(property, name = "LastTriggerUSec")]
    fn last(&self) -> u64 {
        0
    }

    #[zbus(property, name = "Unit")]
    fn unit(&self) -> String {
        "fstrim.service".into()
    }
}

async fn rig() -> (PrivateBus, zbus::Connection, ZbusSystemd, Calls) {
    let calls = Calls::default();
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager(calls.clone()))
        .serve_at(TIMER_PATH, FakeTimer)
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);
    (bus, server, client, calls)
}

#[tokio::test(flavor = "multi_thread")]
async fn services_are_listed_loaded_and_installed_and_bad_names_are_left_out() {
    let (_bus, _server, client, _calls) = rig().await;
    let services = client.list_services().await.unwrap();
    let names: Vec<&str> = services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["broken.service", "sshd.service", "cups.service"]);
    assert!(services[1].is_enabled());
    assert_eq!(services[2].load, "not-loaded");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_timer_says_what_it_starts_and_when_it_fires() {
    let (_bus, _server, client, _calls) = rig().await;
    let timers = client.list_timers().await.unwrap();
    assert_eq!(timers.len(), 1);
    assert_eq!(timers[0].name, "fstrim.timer");
    assert_eq!(timers[0].activates, "fstrim.service");
    assert_eq!(timers[0].next, Some(2_000_000));
    assert_eq!(timers[0].last, None, "a timer that never fired");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_change_is_the_systemd_call_that_does_it_followed_by_a_reload() {
    let (_bus, _server, client, calls) = rig().await;
    for (change, method) in [
        (Enablement::Enable, "EnableUnitFiles"),
        (Enablement::Disable, "DisableUnitFiles"),
        (Enablement::Mask, "MaskUnitFiles"),
        (Enablement::Unmask, "UnmaskUnitFiles"),
    ] {
        calls.lock().unwrap().clear();
        client
            .set_enablement("a.service", change, true)
            .await
            .unwrap();
        let seen = calls.lock().unwrap().clone();
        assert_eq!(
            seen,
            [
                (method.to_owned(), "a.service".to_owned(), true),
                ("Reload".to_owned(), String::new(), true)
            ],
            "{change:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_a_unit_is_not_sent_and_a_refusal_of_systemd_says_why() {
    let (_bus, _server, client, calls) = rig().await;
    for bad in ["../x.service", "a b.service", "x.socket", ""] {
        let error = client
            .set_enablement(bad, Enablement::Enable, false)
            .await
            .unwrap_err();
        assert_eq!(error, UnitError::NotOffered, "{bad:?}");
    }
    assert!(calls.lock().unwrap().is_empty());
    let error = client
        .set_enablement("readonly.service", Enablement::Enable, false)
        .await
        .unwrap_err();
    assert!(
        matches!(&error, UnitError::Failed(m) if m.contains("Read-only")),
        "{error:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_default_target_and_the_one_reached_are_told() {
    let (_bus, _server, client, _calls) = rig().await;
    let targets = client.targets().await.unwrap();
    assert_eq!(targets.default, "graphical.target");
    assert_eq!(targets.current.as_deref(), Some("graphical.target"));
}

struct FakeUnit {
    state: &'static str,
    error: &'static str,
}

#[interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property, name = "LoadState")]
    fn load_state(&self) -> String {
        self.state.into()
    }

    #[zbus(property, name = "LoadError")]
    fn load_error(&self) -> (String, String) {
        (String::new(), self.error.into())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_systemd_did_not_take_says_why_and_one_it_took_says_nothing() {
    let (bus, _server, _client, _calls) = rig().await;
    // A second service on the same bus is not possible, so the fake units live on a second rig.
    drop(bus);
    let calls = Calls::default();
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager(calls))
        .serve_at(
            "/org/freedesktop/systemd1/unit/good",
            FakeUnit {
                state: "loaded",
                error: "",
            },
        )
        .serve_at(
            "/org/freedesktop/systemd1/unit/bad",
            FakeUnit {
                state: "bad-setting",
                error: "Unit has a bad setting: no ExecStart=",
            },
        )
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);
    assert_eq!(client.load_problem("good.service").await.unwrap(), None);
    let problem = client.load_problem("bad.service").await.unwrap().unwrap();
    assert!(problem.contains("no ExecStart"), "{problem}");
    assert_eq!(
        client.load_problem("../x.service").await.unwrap_err(),
        UnitError::NotOffered
    );
}

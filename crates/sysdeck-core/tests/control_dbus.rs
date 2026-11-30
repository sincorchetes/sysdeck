//! Integration test: `ZbusSystemd::control` against a fake `org.freedesktop.systemd1`
//! on a private bus, which records what it is asked and with which flags.

use std::sync::{Arc, Mutex};

use sysdeck_core::dbus::{UnitAction, UnitError, ZbusSystemd};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, fdo, interface, message::Flags, message::Header};

const ROOT: &str = "/org/freedesktop/systemd1";

/// One recorded call: method, unit, the other arguments, and whether the caller said it
/// can wait for the user to authenticate.
type Call = (String, String, String, bool);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.systemd1")]
enum FakeError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoSuchUnit(String),
}

struct FakeManager(Arc<Mutex<Vec<Call>>>);

impl FakeManager {
    fn note(&self, method: &str, name: &str, rest: String, header: &Header<'_>) {
        let interactive = header
            .primary()
            .flags()
            .contains(Flags::ALLOW_INTERACTIVE_AUTH);
        self.0
            .lock()
            .unwrap()
            .push((method.into(), name.into(), rest, interactive));
    }

    /// What the unit called `name` makes the fake answer.
    fn verdict(name: &str) -> Result<(), FakeError> {
        match name {
            "gone.service" => Err(FakeError::NoSuchUnit("no such unit".into())),
            "denied.service" => Err(FakeError::ZBus(zbus::Error::FDO(Box::new(
                fdo::Error::AccessDenied("no".into()),
            )))),
            _ => Ok(()),
        }
    }

    fn job() -> OwnedObjectPath {
        OwnedObjectPath::try_from(format!("{ROOT}/job/1")).unwrap()
    }
}

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn restart_unit(
        &self,
        name: &str,
        mode: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedObjectPath, FakeError> {
        self.note("RestartUnit", name, mode.into(), &header);
        Self::verdict(name).map(|()| Self::job())
    }

    fn reload_unit(
        &self,
        name: &str,
        mode: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedObjectPath, FakeError> {
        self.note("ReloadUnit", name, mode.into(), &header);
        Self::verdict(name).map(|()| Self::job())
    }

    fn stop_unit(
        &self,
        name: &str,
        mode: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<OwnedObjectPath, FakeError> {
        self.note("StopUnit", name, mode.into(), &header);
        Self::verdict(name).map(|()| Self::job())
    }

    fn freeze_unit(&self, name: &str, #[zbus(header)] header: Header<'_>) -> Result<(), FakeError> {
        self.note("FreezeUnit", name, String::new(), &header);
        Self::verdict(name)
    }

    fn thaw_unit(&self, name: &str, #[zbus(header)] header: Header<'_>) -> Result<(), FakeError> {
        self.note("ThawUnit", name, String::new(), &header);
        Self::verdict(name)
    }

    fn kill_unit(
        &self,
        name: &str,
        who: &str,
        signal: i32,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<(), FakeError> {
        self.note("KillUnit", name, format!("{who} {signal}"), &header);
        Self::verdict(name)
    }
}

async fn rig() -> (
    PrivateBus,
    zbus::Connection,
    ZbusSystemd,
    Arc<Mutex<Vec<Call>>>,
) {
    let calls = Arc::<Mutex<Vec<Call>>>::default();
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager(calls.clone()))
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);
    (bus, server, client, calls)
}

fn call(method: &str, name: &str, rest: &str, interactive: bool) -> Call {
    (method.into(), name.into(), rest.into(), interactive)
}

#[tokio::test(flavor = "multi_thread")]
async fn each_action_is_the_systemd_call_that_does_it() {
    let (_bus, _server, client, calls) = rig().await;
    let cases = [
        (
            UnitAction::Restart,
            "a.service",
            call("RestartUnit", "a.service", "replace", true),
        ),
        (
            UnitAction::Reload,
            "a.service",
            call("ReloadUnit", "a.service", "replace", true),
        ),
        (
            UnitAction::Stop,
            "a.service",
            call("StopUnit", "a.service", "replace", true),
        ),
        (
            UnitAction::Freeze,
            "a.service",
            call("FreezeUnit", "a.service", "", true),
        ),
        (
            UnitAction::Thaw,
            "a.service",
            call("ThawUnit", "a.service", "", true),
        ),
        (
            UnitAction::Kill,
            "a.scope",
            call("KillUnit", "a.scope", "all 15", true),
        ),
    ];
    for (action, unit, want) in cases {
        calls.lock().unwrap().clear();

        client.control(unit, action, true).await.unwrap();

        assert_eq!(*calls.lock().unwrap(), [want], "{action:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn polkit_may_ask_for_a_password_only_when_the_call_is_interactive() {
    let (_bus, _server, client, calls) = rig().await;

    client
        .control("a.service", UnitAction::Stop, true)
        .await
        .unwrap();
    client
        .control("a.service", UnitAction::Stop, false)
        .await
        .unwrap();

    let asked: Vec<bool> = calls.lock().unwrap().iter().map(|c| c.3).collect();
    assert_eq!(asked, [true, false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_apply_to_a_kind_of_unit_never_reaches_systemd() {
    let (_bus, _server, client, calls) = rig().await;

    for (unit, action) in [
        ("user.slice", UnitAction::Stop),
        ("user.slice", UnitAction::Restart),
        ("session-2.scope", UnitAction::Restart),
        ("sshd.socket", UnitAction::Kill),
        ("odd", UnitAction::Freeze),
    ] {
        let result = client.control(unit, action, true).await;
        assert_eq!(result, Err(UnitError::NotOffered), "{unit} {action:?}");
    }

    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slice_can_still_be_frozen() {
    let (_bus, _server, client, calls) = rig().await;

    client
        .control("user.slice", UnitAction::Freeze, true)
        .await
        .unwrap();

    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_answers_of_systemd_become_what_the_user_needs_to_know() {
    let (_bus, _server, client, _calls) = rig().await;

    let gone = client
        .control("gone.service", UnitAction::Restart, true)
        .await;
    let denied = client
        .control("denied.service", UnitAction::Stop, true)
        .await;
    let kill = client
        .control("gone.service", UnitAction::Freeze, true)
        .await;

    assert_eq!(gone, Err(UnitError::Gone));
    assert_eq!(denied, Err(UnitError::Denied));
    assert_eq!(
        kill,
        Err(UnitError::Gone),
        "the calls that answer nothing too"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_systemd_on_the_bus_it_is_a_failure_that_says_why() {
    let bus = PrivateBus::start(); // nobody owns org.freedesktop.systemd1
    let client = ZbusSystemd::new(bus.connect().await);

    let result = client.control("a.service", UnitAction::Stop, true).await;

    assert!(matches!(result, Err(UnitError::Failed(_))), "{result:?}");
}

//! Integration test: `ZbusSystemd` against a fake `org.freedesktop.systemd1`
//! served on a private bus. Run it with `t-int` (`dbus-run-session`).

use sysdeck::dbus::{SystemdClient, UnitState, ZbusSystemd};
use zbus::{Connection, OwnedObjectPath, connection::Builder, interface};

const ROOT: &str = "/org/freedesktop/systemd1";

struct FakeManager;

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn load_unit(&self, name: &str) -> zbus::fdo::Result<OwnedObjectPath> {
        let leaf = match name {
            "up.service" => "up",
            "broken.service" => "broken",
            "odd.service" => "odd",
            _ => return Err(zbus::fdo::Error::Failed(format!("no such unit: {name}"))),
        };
        Ok(OwnedObjectPath::try_from(format!("{ROOT}/unit/{leaf}")).unwrap())
    }
}

struct FakeUnit(&'static str);

#[interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property)]
    fn active_state(&self) -> String {
        self.0.to_owned()
    }
}

/// Starts the fake systemd on the session bus, or `None` unless the private-bus
/// opt-in is set. The opt-in matters: on a real desktop the session bus already
/// has `systemd --user` owning `org.freedesktop.systemd1`.
async fn fake_systemd() -> Option<(Connection, ZbusSystemd)> {
    std::env::var_os("SYSDECK_TEST_PRIVATE_BUS")?;
    let server = Builder::session()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(format!("{ROOT}/unit/up"), FakeUnit("active"))
        .serve_at(format!("{ROOT}/unit/broken"), FakeUnit("failed"))
        .serve_at(format!("{ROOT}/unit/odd"), FakeUnit("weird"))
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(Connection::session().await.unwrap());
    Some((server, client))
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_unit_states_over_dbus() {
    let Some((_server, client)) = fake_systemd().await else {
        eprintln!("skipped: SYSDECK_TEST_PRIVATE_BUS not set (use `t-int`)");
        return;
    };
    assert_eq!(
        client.unit_state("up.service").await.unwrap(),
        UnitState::Active
    );
    assert_eq!(
        client.unit_state("broken.service").await.unwrap(),
        UnitState::Failed
    );
    assert_eq!(
        client.unit_state("odd.service").await.unwrap(),
        UnitState::Other("weird".into())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_unit_is_an_error() {
    let Some((_server, client)) = fake_systemd().await else {
        eprintln!("skipped: SYSDECK_TEST_PRIVATE_BUS not set (use `t-int`)");
        return;
    };
    assert!(client.unit_state("missing.service").await.is_err());
}

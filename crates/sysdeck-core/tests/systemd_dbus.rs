//! Integration test: `ZbusSystemd` against a fake `org.freedesktop.systemd1`
//! served on a private bus.

use sysdeck_core::dbus::{SystemdClient, UnitState, ZbusSystemd};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedObjectPath, interface};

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

/// Starts the fake systemd on its own bus; keep the returned values alive.
async fn fake_systemd() -> (PrivateBus, Connection, ZbusSystemd) {
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager)
        .serve_at(format!("{ROOT}/unit/up"), FakeUnit("active"))
        .serve_at(format!("{ROOT}/unit/broken"), FakeUnit("failed"))
        .serve_at(format!("{ROOT}/unit/odd"), FakeUnit("weird"))
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);
    (bus, server, client)
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_unit_states_over_dbus() {
    let (_bus, _server, client) = fake_systemd().await;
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
    let (_bus, _server, client) = fake_systemd().await;
    assert!(client.unit_state("missing.service").await.is_err());
}

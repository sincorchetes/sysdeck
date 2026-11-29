//! Integration test: the firewall task against a fake `org.freedesktop.systemd1`
//! that flips a unit's state and emits `PropertiesChanged`.

use std::time::Duration;

use sysdeck_core::{
    dbus::UnitState,
    firewall::{Backend, FirewallStatus},
};
use sysdeck_firewall::{Message, tasks};
use sysdeck_panel::{Outbox, Update};
use sysdeck_testutil::PrivateBus;
use tokio::{sync::mpsc, time::timeout};
use zbus::{Connection, OwnedObjectPath, interface};

const ROOT: &str = "/org/freedesktop/systemd1";
const WAIT: Duration = Duration::from_secs(5);
const ID: &str = sysdeck_firewall::ID;

struct FakeManager;

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    fn load_unit(&self, name: &str) -> zbus::fdo::Result<OwnedObjectPath> {
        let leaf = name.trim_end_matches(".service");
        Ok(OwnedObjectPath::try_from(format!("{ROOT}/unit/{leaf}")).unwrap())
    }

    fn subscribe(&self) {}
}

struct FakeUnit(String);

#[interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property)]
    fn active_state(&self) -> String {
        self.0.clone()
    }
}

/// Starts the fake systemd on its own bus; keep the returned values alive.
async fn fake_systemd() -> (PrivateBus, Connection) {
    let bus = PrivateBus::start();
    let mut builder = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager);
    for backend in Backend::ALL {
        let leaf = backend.unit().trim_end_matches(".service");
        builder = builder.serve_at(format!("{ROOT}/unit/{leaf}"), FakeUnit("inactive".into()));
    }
    let server = builder.build().await.unwrap();
    (bus, server)
}

async fn set_state(server: &Connection, backend: Backend, state: &str) {
    let leaf = backend.unit().trim_end_matches(".service");
    let iface = server
        .object_server()
        .interface::<_, FakeUnit>(format!("{ROOT}/unit/{leaf}"))
        .await
        .unwrap();
    iface.get_mut().await.0 = state.to_owned();
    iface
        .get()
        .await
        .active_state_changed(iface.signal_emitter())
        .await
        .unwrap();
}

/// The next message the status task sent, as the panel would get it.
async fn next_message(rx: &mut mpsc::Receiver<Update>) -> Message {
    let update = timeout(WAIT, rx.recv()).await.expect("timed out").unwrap();
    assert_eq!(update.panel, ID);
    *update
        .message
        .downcast::<Message>()
        .expect("a firewall message")
}

async fn next_status(rx: &mut mpsc::Receiver<Update>) -> FirewallStatus {
    match next_message(rx).await {
        Message::Status(Ok(status)) => status,
        Message::Status(Err(e)) => panic!("unexpected error: {e}"),
        Message::Rules(_) => panic!("the status task must not send rules"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn status_follows_service_state_changes() {
    let (bus, server) = fake_systemd().await;
    let (tx, mut rx) = mpsc::channel::<Update>(16);
    tokio::spawn(tasks::status(bus.connect().await, Outbox::new(ID, tx)));

    let first = next_status(&mut rx).await;
    assert_eq!(first.active_backend(), None);

    set_state(&server, Backend::FirewallService, "active").await;
    let second = next_status(&mut rx).await;
    assert_eq!(second.active_backend(), Some(Backend::FirewallService));
    assert!(
        second
            .services
            .contains(&(Backend::FirewallService, UnitState::Active))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn task_stops_when_the_ui_is_gone() {
    let (bus, server) = fake_systemd().await;
    let (tx, mut rx) = mpsc::channel::<Update>(16);
    let task = tokio::spawn(tasks::status(bus.connect().await, Outbox::new(ID, tx)));

    next_status(&mut rx).await;
    drop(rx);
    set_state(&server, Backend::Nftables, "active").await;
    timeout(WAIT, task)
        .await
        .expect("task did not stop")
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_systemd_is_reported_as_an_error() {
    let bus = PrivateBus::start(); // nobody owns org.freedesktop.systemd1
    let (tx, mut rx) = mpsc::channel::<Update>(16);
    tokio::spawn(tasks::status(bus.connect().await, Outbox::new(ID, tx)));

    match next_message(&mut rx).await {
        Message::Status(Err(_)) => {}
        other => panic!("expected an error, got {other:?}"),
    }
}

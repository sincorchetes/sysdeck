//! Integration test: the firewall task against a fake `org.freedesktop.systemd1`
//! that flips a unit's state and emits `PropertiesChanged`.
//! Run it with `t-int` (private bus, `SYSDECK_TEST_PRIVATE_BUS=1`).

use std::time::Duration;

use sysdeck::{
    app::Msg,
    dbus::UnitState,
    firewall::{Backend, FirewallStatus},
    tasks,
};
use tokio::{sync::mpsc, time::timeout};
use zbus::{Connection, OwnedObjectPath, connection::Builder, interface};

const ROOT: &str = "/org/freedesktop/systemd1";
const WAIT: Duration = Duration::from_secs(5);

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

async fn fake_systemd() -> Option<Connection> {
    std::env::var_os("SYSDECK_TEST_PRIVATE_BUS")?;
    let mut builder = Builder::session()
        .name("org.freedesktop.systemd1")
        .serve_at(ROOT, FakeManager);
    for backend in Backend::ALL {
        let leaf = backend.unit().trim_end_matches(".service");
        builder = builder.serve_at(format!("{ROOT}/unit/{leaf}"), FakeUnit("inactive".into()));
    }
    Some(builder.build().await.unwrap())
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

async fn next_status(rx: &mut mpsc::Receiver<Msg>) -> FirewallStatus {
    match timeout(WAIT, rx.recv()).await.expect("timed out").unwrap() {
        Msg::Firewall(Ok(status)) => status,
        Msg::Firewall(Err(e)) => panic!("unexpected error: {e}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn status_follows_service_state_changes() {
    let Some(server) = fake_systemd().await else {
        eprintln!("skipped: SYSDECK_TEST_PRIVATE_BUS not set (use `t-int`)");
        return;
    };
    let (tx, mut rx) = mpsc::channel(16);
    tokio::spawn(tasks::firewall(Connection::session().await.unwrap(), tx));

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
async fn task_exits_quietly_when_the_ui_is_gone() {
    let Some(_server) = fake_systemd().await else {
        eprintln!("skipped: SYSDECK_TEST_PRIVATE_BUS not set (use `t-int`)");
        return;
    };
    let (tx, rx) = mpsc::channel(16);
    drop(rx);
    let task = tokio::spawn(tasks::firewall(Connection::session().await.unwrap(), tx));
    timeout(WAIT, task)
        .await
        .expect("task did not stop")
        .unwrap();
}

//! Cancelling is tried against a fake transaction, not the real daemon: its `dummy` backend
//! crashes when it is asked to stop what it is doing.

use sysdeck_testutil::PrivateBus;
use zbus::{ObjectPath, interface, object_server::SignalEmitter};

use super::*;
use crate::model::Exit;

const FAKE_PATH: &str = "/1_fake";
const CANCELLED: u32 = 3;

struct FakeManager;

#[interface(name = "org.freedesktop.PackageKit")]
impl FakeManager {
    fn create_transaction(&self) -> OwnedObjectPath {
        ObjectPath::from_static_str_unchecked(FAKE_PATH).into()
    }
}

/// A transaction that works for ever, until it is asked to stop.
#[derive(Default)]
struct Endless {
    started: Arc<Notify>,
}

#[interface(name = "org.freedesktop.PackageKit.Transaction")]
impl Endless {
    fn set_hints(&self, _hints: Vec<String>) {}

    fn update_packages(&self) {
        self.started.notify_one();
    }

    async fn cancel(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        Self::finished(&emitter, CANCELLED, 0).await.unwrap();
    }

    #[zbus(signal)]
    async fn finished(emitter: &SignalEmitter<'_>, exit: u32, runtime: u32) -> zbus::Result<()>;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_asked_to_stop_is_cancelled_in_packagekit() {
    let bus = PrivateBus::start();
    let _daemon = bus
        .builder()
        .name(SERVICE)
        .serve_at(MANAGER_PATH, FakeManager)
        .serve_at(FAKE_PATH, Endless::default())
        .build()
        .await
        .unwrap();
    let cancel = Arc::new(Notify::new());
    // The permit is kept, so asking before the transaction listens is still heard.
    cancel.notify_one();
    let options = Options {
        cancel: Some(cancel),
        ..Options::default()
    };
    let done = run(
        &bus.connect().await,
        "UpdatePackages",
        &(),
        options,
        Limits::READ,
    )
    .await
    .unwrap();
    assert_eq!(done.exit, Exit::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_leaves_the_bus_is_not_waited_for() {
    let bus = PrivateBus::start();
    let started = Arc::new(Notify::new());
    let endless = Endless {
        started: started.clone(),
    };
    let daemon = bus
        .builder()
        .name(SERVICE)
        .serve_at(MANAGER_PATH, FakeManager)
        .serve_at(FAKE_PATH, endless)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    let change = run(
        &client,
        "UpdatePackages",
        &(),
        Options::default(),
        Limits::CHANGE,
    );
    let leave = async {
        started.notified().await;
        daemon.release_name(SERVICE).await.unwrap();
    };
    let both = async { tokio::join!(change, leave) };
    let (done, ()) = tokio::time::timeout(Duration::from_secs(10), both)
        .await
        .expect("it was waited for");
    assert!(matches!(done, Err(Error::Failed(_))), "{done:?}");
}

#[test]
fn the_limits_of_a_read_are_shorter_than_those_of_a_change() {
    assert!(Limits::READ.total < Limits::CHANGE.total);
    assert!(Limits::READ.silence < Limits::CHANGE.silence);
    assert!(Limits::CHANGE.silence <= Limits::CHANGE.total);
}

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
struct Endless;

#[interface(name = "org.freedesktop.PackageKit.Transaction")]
impl Endless {
    fn set_hints(&self, _hints: Vec<String>) {}

    fn update_packages(&self) {}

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
        .serve_at(FAKE_PATH, Endless)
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

#[test]
fn the_limits_of_a_read_are_shorter_than_those_of_a_change() {
    assert!(Limits::READ.total < Limits::CHANGE.total);
    assert!(Limits::READ.silence < Limits::CHANGE.silence);
    assert!(Limits::CHANGE.silence <= Limits::CHANGE.total);
}

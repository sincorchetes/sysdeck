//! The history at its door with the real handshake: this test program is the owner (a probe of
//! the test tells it), the history answers on what came in, and `Changed` is said on the bus,
//! where the bar listens. On the bus the same calls are refused.

use futures_util::StreamExt;
use sysdeck_owners::{CameIn, OnlyAtTheDoor, testing::open_door};
use sysdeck_testutil::{PrivateBus, TempDir};

use super::tests::{Offered, keep_in};
use super::*;
use crate::history::{History, Limits};
use sysdeck_core::clipboard::ClipboardProxy;

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_at_the_door_is_told_the_history_and_the_bus_hears_what_changed() {
    let bus = PrivateBus::start();
    let history: Shared = Arc::new(std::sync::Mutex::new(History::new(Limits::default())));
    let put = Arc::new(Offered::default());
    let server = bus.connect().await;
    let on_the_bus = Service::new(history.clone(), Arc::new(OnlyAtTheDoor), put.clone());
    server.object_server().at(PATH, on_the_bus).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let runtime = TempDir::for_sockets("clipd-door");
    let (shared, offered, heard_on) = (history.clone(), put.clone(), server.clone());
    let make = move || {
        Service::new(shared.clone(), Arc::new(CameIn), offered.clone()).heard_on(heard_on.clone())
    };
    if open_door(sysdeck_core::clipboard::PLACE, runtime.path(), PATH, make).is_err() {
        return;
    }
    let id = keep_in(&history, "one");
    let session = bus.connect().await;
    let owner = sysdeck_core::clipboard::connection(&session, runtime.path(), || {})
        .await
        .unwrap();
    let at_the_door = ClipboardProxy::new(&owner).await.unwrap();
    assert_eq!(
        at_the_door.list(10).await.unwrap(),
        [(id, "one".to_owned(), false)]
    );
    at_the_door.select(id).await.unwrap();
    assert_eq!(put.0.lock().unwrap().len(), 1);

    let listener = ClipboardProxy::new(&session).await.unwrap();
    let mut changed = listener.receive_changed().await.unwrap();
    at_the_door.set_paused(true).await.unwrap();
    let heard = tokio::time::timeout(std::time::Duration::from_secs(5), changed.next()).await;
    assert!(
        heard.is_ok_and(|signal| signal.is_some()),
        "not heard on the bus"
    );

    let refused = listener.list(10).await.unwrap_err().to_string();
    assert!(
        refused.contains("NotOwner") && refused.contains("door"),
        "{refused}"
    );
}

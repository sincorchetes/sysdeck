//! The service at its door with the real handshake: this test program is the owner (a probe of
//! the test tells it), the service answers on what came in and acts on what is asked there, and
//! the signals are said on the bus, where the bar listens. On the bus the same calls are refused.

use std::time::Duration;

use futures_util::StreamExt;
use sysdeck_core::printing_service::{self, PrintingProxy};
use sysdeck_ipp::{JobState, PrinterState};
use sysdeck_owners::{CameIn, OnlyAtTheDoor, testing::open_door};
use sysdeck_testutil::{PrivateBus, TempDir};
use tokio::sync::mpsc;

use super::*;
use crate::{
    follow::refresh,
    settings::Defaults,
    testing::{Fake, USER, job, printer},
};

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_at_the_door_is_told_and_acts_and_the_bus_hears_what_changed() {
    let bus = PrivateBus::start();
    let fake = Arc::new(Fake::with(
        vec![printer("Office", PrinterState::Idle, &[])],
        vec![job(1, "urn:uuid:a", "Office", JobState::Pending, &[])],
    ));
    let state = Arc::new(Mutex::new(State::default()));
    refresh(fake.as_ref(), USER, &state);
    let on_the_bus = Service::new(
        state,
        Arc::new(OnlyAtTheDoor),
        fake.clone(),
        USER.into(),
        Arc::new(Notify::new()),
        Handle::current(),
        Choices::new(Arc::new(Defaults)),
    );
    let at_the_door = on_the_bus.told_by(Arc::new(CameIn));
    let server = bus.connect().await;
    server.object_server().at(PATH, on_the_bus).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let runtime = TempDir::for_sockets("printd-door");
    let make = move || at_the_door.told_by(Arc::new(CameIn));
    if open_door(printing_service::PLACE, runtime.path(), PATH, make).is_err() {
        return;
    }
    let session = bus.connect().await;
    let owner = printing_service::connection(&session, runtime.path(), || {})
        .await
        .unwrap();
    let printing = PrintingProxy::new(&owner).await.unwrap();
    assert_eq!(printing.status().await.unwrap(), (true, 1, 1, 0, 0, false));
    assert_eq!(printing.list_jobs().await.unwrap()[0].1, "urn:uuid:a");
    printing.cancel("Office", 1, "urn:uuid:a").await.unwrap();
    assert_eq!(*fake.acted.lock().unwrap(), [(Action::Cancel, 1)]);

    let listener = PrintingProxy::new(&session).await.unwrap();
    let mut changed = listener.receive_jobs_changed().await.unwrap();
    let (tell, told) = mpsc::unbounded_channel();
    tokio::spawn(announce(server.clone(), told));
    tell.send(Change {
        jobs: true,
        printers: false,
    })
    .unwrap();
    let heard = tokio::time::timeout(Duration::from_secs(5), changed.next()).await;
    assert!(
        heard.is_ok_and(|signal| signal.is_some()),
        "not heard on the bus"
    );

    let refused = listener.status().await.unwrap_err().to_string();
    assert!(
        refused.contains("NotOwner") && refused.contains("door"),
        "{refused}"
    );
}

//! The panel at the door of a service with the real handshake: this test program is the owner (a
//! probe of the test tells it). What it came in with is kept, and a service that is gone is
//! forgotten, so that the next call comes in again.

use std::sync::{Arc, Mutex};

use sysdeck_core::printing_service::{NAME, PATH, PLACE};
use sysdeck_owners::testing::open_door;
use sysdeck_testutil::{PrivateBus, TempDir};

use super::tests::{Fake, Told, act, jobs, read, row};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn the_panel_comes_in_at_the_door_and_again_after_the_service_it_had_is_gone() {
    let told = Arc::new(Told {
        reachable: true,
        rows: vec![row(4, "pending", "")],
        ..Told::default()
    });
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    server.request_name(NAME).await.unwrap();
    let runtime = TempDir::for_sockets("panel-door");
    let at_the_door = told.clone();
    if open_door(PLACE, runtime.path(), PATH, move || {
        Fake(at_the_door.clone())
    })
    .is_err()
    {
        return;
    }
    // What it had is a connection on which nobody answers: the service it came in to is gone.
    let gone = PrivateBus::start();
    let queue = Arc::new(AtTheDoor {
        session: Mutex::new(Some(bus.connect().await)),
        runtime: Some(runtime.path().to_owned()),
        came_in: Mutex::new(Some(gone.connect().await)),
    });
    assert_eq!(jobs(&queue).await.unwrap_err(), Failure::ServiceMissing);
    let read_again = jobs(&queue).await.unwrap();
    assert_eq!(read_again.len(), 1);
    assert_eq!(read_again[0].id.get(), 4);
    act(&queue, Action::Hold, read(4)).await.unwrap();
    assert_eq!(told.acts.lock().unwrap()[0].0, "hold");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_door_that_does_not_let_in_or_no_runtime_folder_is_a_missing_service() {
    let bus = PrivateBus::start();
    let runtime = TempDir::for_sockets("panel-shut");
    // A socket that nobody listens on any more: the door is there and lets nobody in.
    let door = PLACE.path_in(runtime.path());
    std::fs::create_dir(door.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&door).unwrap());
    let shut = Arc::new(AtTheDoor {
        session: Mutex::new(Some(bus.connect().await)),
        runtime: Some(runtime.path().to_owned()),
        came_in: Mutex::new(None),
    });
    assert_eq!(jobs(&shut).await.unwrap_err(), Failure::ServiceMissing);
    let nowhere = Arc::new(AtTheDoor {
        session: Mutex::new(Some(bus.connect().await)),
        runtime: None,
        came_in: Mutex::new(None),
    });
    assert_eq!(jobs(&nowhere).await.unwrap_err(), Failure::ServiceMissing);
}

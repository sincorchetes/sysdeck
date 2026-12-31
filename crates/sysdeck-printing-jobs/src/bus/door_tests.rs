//! The box at the door of a service with the real handshake: this test program is the owner (a
//! probe of the test tells it). It reads and acts at the door and hears the signals on the bus; a
//! door that does not let it in is a missing service.

use std::{
    sync::{Arc, Mutex, mpsc::channel},
    time::Duration,
};

use sysdeck_core::printing_service::{self, NAME, PATH};
use sysdeck_owners::testing::open_door;
use sysdeck_testutil::{PrivateBus, TempDir};
use tokio::sync::mpsc::unbounded_channel;

use super::tests::{Fake, Told, next, pin, row};
use super::*;
use crate::row::Action;

#[tokio::test(flavor = "multi_thread")]
async fn the_box_reads_and_acts_at_the_door_and_hears_the_bus() {
    let told = Arc::new(Told {
        reachable: true,
        rows: Mutex::new(vec![row(1, "pending")]),
        ..Told::default()
    });
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    // On the bus the name and the signals; nothing it is asked there is answered.
    server.request_name(NAME).await.unwrap();
    let runtime = TempDir::for_sockets("jobs-door");
    let at_the_door = told.clone();
    let make = move || Fake(at_the_door.clone());
    if open_door(printing_service::PLACE, runtime.path(), PATH, make).is_err() {
        return;
    }
    let session = bus.connect().await;
    let service = printing_service::connection(&session, runtime.path(), || {})
        .await
        .unwrap();
    let (events, heard) = channel();
    let (acts, mut wanted) = unbounded_channel();
    let serving = tokio::spawn(async move {
        let tell = move |event| {
            let _ = events.send(event);
        };
        serve(&session, &service, &tell, &mut wanted).await;
    });
    assert!(matches!(next(&heard), Some(Event::Jobs(rows)) if rows.len() == 1));

    *told.rows.lock().unwrap() = vec![row(1, "pending"), row(2, "pending")];
    let mut again = None;
    for _ in 0..40 {
        server
            .emit_signal(Option::<&str>::None, PATH, NAME, "JobsChanged", &())
            .await
            .unwrap();
        if let Ok(event) = heard.recv_timeout(Duration::from_millis(250)) {
            again = Some(event);
            break;
        }
    }
    assert!(matches!(again, Some(Event::Jobs(rows)) if rows.len() == 2));

    acts.send(Act::Do(Action::Release, pin(2))).unwrap();
    let answered = loop {
        match next(&heard) {
            Some(Event::Answered(answer)) => break answer,
            Some(_) => {}
            None => panic!("no answer"),
        }
    };
    assert_eq!(answered, Answer::Done(Action::Release));
    assert_eq!(told.acts.lock().unwrap()[0].2, 2);
    acts.send(Act::Quit).unwrap();
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .unwrap()
        .unwrap();
}

/// What `open` tells to begin with, for the runtime folder `runtime`; it is closed afterwards.
async fn opened_with(runtime: Option<std::path::PathBuf>) -> Option<Event> {
    let bus = PrivateBus::start();
    let session = bus.connect().await;
    let (events, heard) = channel();
    let (acts, mut wanted) = unbounded_channel();
    let serving = tokio::spawn(async move {
        let tell = move |event| {
            let _ = events.send(event);
        };
        open(&session, runtime, &tell, &mut wanted).await;
    });
    let first = next(&heard);
    assert!(!serving.is_finished(), "it stays until the box is closed");
    acts.send(Act::Quit).unwrap();
    tokio::time::timeout(Duration::from_secs(5), serving)
        .await
        .unwrap()
        .unwrap();
    first
}

#[tokio::test(flavor = "multi_thread")]
async fn a_door_that_does_not_let_in_or_no_runtime_folder_is_a_missing_service() {
    let runtime = TempDir::for_sockets("jobs-shut");
    // A socket that nobody listens on any more: the door is there and lets nobody in.
    let door = printing_service::PLACE.path_in(runtime.path());
    std::fs::create_dir(door.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&door).unwrap());
    assert!(matches!(
        opened_with(Some(runtime.path().to_owned())).await,
        Some(Event::Missing)
    ));
    assert!(matches!(opened_with(None).await, Some(Event::Missing)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_goes_between_the_status_and_the_list_is_missing_and_not_cups() {
    let told = Arc::new(Told {
        reachable: true,
        fails: Some("gone"),
        ..Told::default()
    });
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    server.object_server().at(PATH, Fake(told)).await.unwrap();
    server.request_name(NAME).await.unwrap();
    let proxy = PrintingProxy::new(&bus.connect().await).await.unwrap();
    assert!(matches!(read(&proxy).await, Event::Missing));
}

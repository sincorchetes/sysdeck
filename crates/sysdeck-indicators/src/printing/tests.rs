use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_core::{
    bar_indicators::Indicator,
    printing_service::{self, PATH},
};
use sysdeck_owners::testing::open_door;
use sysdeck_testutil::{PrivateBus, TempDir};
use zbus::interface;

use super::*;
use crate::icon::{Tone, glyph};

struct Fake(Arc<Mutex<Status>>);

#[interface(name = "org.sysdeck.Printing1")]
impl Fake {
    async fn status(&self) -> Status {
        *self.0.lock().unwrap()
    }
}

async fn serve(bus: &PrivateBus, status: Status) -> (Connection, Arc<Mutex<Status>>) {
    let held = Arc::new(Mutex::new(status));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Fake(held.clone()))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    (server, held)
}

async fn signal(server: &Connection, member: &str) {
    server
        .emit_signal(
            Option::<&str>::None,
            PATH,
            "org.sysdeck.Printing1",
            member,
            &(),
        )
        .await
        .unwrap();
}

#[test]
fn nothing_going_on_is_no_icon_and_the_worst_is_what_shows() {
    let of = |status| state_of(Some(status));
    assert_eq!(state_of(None), None);
    assert_eq!(of((false, 1, 5, 5, 5, true)), None, "cups does not answer");
    assert_eq!(of((true, 2, 0, 0, 0, false)), None, "all is quiet");
    assert_eq!(
        of((true, 2, 3, 0, 0, false)),
        Some(State::Printing(Printing::Queued(3)))
    );
    assert_eq!(
        of((true, 2, 3, 1, 0, false)),
        Some(State::Printing(Printing::Printing(1)))
    );
    assert_eq!(
        of((true, 2, 3, 1, 0, true)),
        Some(State::Printing(Printing::Attention))
    );
    assert_eq!(
        of((true, 2, 3, 1, 2, true)),
        Some(State::Printing(Printing::Failed(2)))
    );
}

#[test]
fn the_icon_is_the_printer_in_the_color_of_how_urgent_it_is() {
    let icon = |state| State::Printing(state).icon();
    for (state, tone) in [
        (Printing::Queued(1), Tone::Text),
        (Printing::Printing(1), Tone::Accent),
        (Printing::Attention, Tone::Bad),
        (Printing::Failed(1), Tone::Bad),
    ] {
        assert_eq!(
            (icon(state).glyph, icon(state).tone),
            (glyph::PRINTER, tone)
        );
    }
    assert_eq!(glyph::PRINTER, '\u{f02f}');
    assert_eq!(
        State::Printing(Printing::Attention).indicator(),
        Indicator::Printing
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_has_no_icon() {
    let bus = PrivateBus::start();
    let runtime = TempDir::for_sockets("ind-print-none");
    assert_eq!(read_on(&bus.connect().await, runtime.path()).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_service_that_is_there_says_at_its_door_what_is_going_on() {
    let bus = PrivateBus::start();
    let (_server, status) = serve(&bus, (true, 1, 0, 0, 0, false)).await;
    let runtime = TempDir::for_sockets("ind-print-door");
    let at_the_door = status.clone();
    let make = move || Fake(at_the_door.clone());
    if open_door(printing_service::PLACE, runtime.path(), PATH, make).is_err() {
        return;
    }
    let client = bus.connect().await;
    assert_eq!(read_on(&client, runtime.path()).await, None);
    *status.lock().unwrap() = (true, 1, 2, 1, 0, false);
    assert_eq!(
        read_on(&client, runtime.path()).await,
        Some(State::Printing(Printing::Printing(1)))
    );
    *status.lock().unwrap() = (false, 0, 0, 0, 0, false);
    assert_eq!(read_on(&client, runtime.path()).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_whose_door_does_not_let_in_has_no_icon() {
    let bus = PrivateBus::start();
    let (_server, _status) = serve(&bus, (true, 1, 2, 1, 0, false)).await;
    let runtime = TempDir::for_sockets("ind-print-shut");
    // A socket that nobody listens on any more: the door is there and lets nobody in.
    let door = printing_service::PLACE.path_in(runtime.path());
    std::fs::create_dir(door.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&door).unwrap());
    assert_eq!(read_on(&bus.connect().await, runtime.path()).await, None);
}

/// Waits for what `send` makes the follower tell, trying again while the follower subscribes.
async fn told_after(told: &mut mpsc::Receiver<()>, mut send: impl AsyncFnMut()) -> bool {
    for _ in 0..40 {
        send().await;
        if tokio::time::timeout(Duration::from_millis(250), told.recv())
            .await
            .is_ok_and(|told| told.is_some())
        {
            return true;
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn each_signal_of_the_service_is_told_and_another_name_is_not() {
    let bus = PrivateBus::start();
    let (server, _status) = serve(&bus, (true, 1, 1, 0, 0, false)).await;
    let connection = bus.connect().await;
    let (events, mut told) = mpsc::channel(1);
    let follower = tokio::spawn(async move { follow_on(&connection, &events).await });
    assert!(
        told_after(&mut told, async || signal(&server, "JobsChanged").await).await,
        "a change of the jobs was not told"
    );
    assert!(
        told_after(&mut told, async || signal(&server, "PrintersChanged").await).await,
        "a change of the printers was not told"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    while told.try_recv().is_ok() {}
    let other = bus.connect().await;
    other.request_name("org.example.Other").await.unwrap();
    let told = tokio::time::timeout(Duration::from_millis(600), told.recv()).await;
    follower.abort();
    assert!(told.is_err(), "the name of another program was told");
}

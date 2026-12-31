use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_clipboardd::{
    history::{History, Limits},
    put::Put,
    service::{PATH, Service},
};
use sysdeck_core::bar_indicators::Indicator;
use sysdeck_owners::{CameIn, Everyone, testing::open_door};
use sysdeck_testutil::{PrivateBus, TempDir};

use super::*;
use crate::icon::{Tone, glyph};

struct NoPut;

impl Put for NoPut {
    fn put(&self, _: &sysdeck_clipboardd::history::Content) -> Result<(), String> {
        Ok(())
    }
}

async fn serve(bus: &PrivateBus) -> (Connection, Arc<Mutex<History>>) {
    let history = Arc::new(Mutex::new(History::new(Limits::default())));
    let server = bus.connect().await;
    server
        .object_server()
        .at(
            PATH,
            Service::new(history.clone(), Arc::new(Everyone), Arc::new(NoPut)),
        )
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    (server, history)
}

#[test]
fn no_service_is_no_icon_and_the_service_says_whether_it_keeps_what_is_copied() {
    assert_eq!(state_of(None), None);
    assert_eq!(
        state_of(Some(false)),
        Some(State::Clipboard(Clipboard::Keeping))
    );
    assert_eq!(
        state_of(Some(true)),
        Some(State::Clipboard(Clipboard::Paused))
    );
}

#[test]
fn the_clipboard_is_the_text_color_while_it_keeps_and_muted_while_paused() {
    let icon = |state| State::Clipboard(state).icon();
    assert_eq!(
        (
            icon(Clipboard::Keeping).glyph,
            icon(Clipboard::Keeping).tone
        ),
        (glyph::CLIPBOARD, Tone::Text)
    );
    assert_eq!(
        (icon(Clipboard::Paused).glyph, icon(Clipboard::Paused).tone),
        (glyph::CLIPBOARD, Tone::Muted)
    );
    assert_eq!(glyph::CLIPBOARD, '\u{f328}');
    assert_eq!(
        State::Clipboard(Clipboard::Keeping).indicator(),
        Indicator::Clipboard
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_that_is_not_there_has_no_icon() {
    let bus = PrivateBus::start();
    let runtime = TempDir::for_sockets("ind-clip-none");
    assert_eq!(read_on(&bus.connect().await, runtime.path()).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_service_that_is_there_says_at_its_door_whether_it_is_paused() {
    let bus = PrivateBus::start();
    let (_server, history) = serve(&bus).await;
    let runtime = TempDir::for_sockets("ind-clip-door");
    let at_the_door = history.clone();
    let make = move || Service::new(at_the_door.clone(), Arc::new(CameIn), Arc::new(NoPut));
    if open_door(clipboard::PLACE, runtime.path(), PATH, make).is_err() {
        return;
    }
    let client = bus.connect().await;
    assert_eq!(
        read_on(&client, runtime.path()).await,
        Some(State::Clipboard(Clipboard::Keeping))
    );
    history.lock().unwrap().set_paused(true);
    assert_eq!(
        read_on(&client, runtime.path()).await,
        Some(State::Clipboard(Clipboard::Paused))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_whose_door_does_not_let_in_has_no_icon() {
    let bus = PrivateBus::start();
    let (_server, _history) = serve(&bus).await;
    let runtime = TempDir::for_sockets("ind-clip-shut");
    // A socket that nobody listens on any more: the door is there and lets nobody in.
    let door = clipboard::PLACE.path_in(runtime.path());
    std::fs::create_dir(door.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&door).unwrap());
    assert_eq!(read_on(&bus.connect().await, runtime.path()).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn pausing_is_told_and_another_name_coming_is_not() {
    let bus = PrivateBus::start();
    let (_server, _history) = serve(&bus).await;
    let connection = bus.connect().await;
    let (events, mut told) = mpsc::channel(1);
    let follower = tokio::spawn(async move { follow_on(&connection, &events).await });
    let proxy = ClipboardProxy::new(&bus.connect().await).await.unwrap();
    let mut heard = false;
    for _ in 0..40 {
        proxy.set_paused(true).await.unwrap();
        if tokio::time::timeout(Duration::from_millis(250), told.recv())
            .await
            .is_ok_and(|told| told.is_some())
        {
            heard = true;
            break;
        }
    }
    assert!(heard, "a pause was not told");
    tokio::time::sleep(Duration::from_millis(300)).await;
    while told.try_recv().is_ok() {}
    let other = bus.connect().await;
    other.request_name("org.example.Other").await.unwrap();
    let told = tokio::time::timeout(Duration::from_millis(600), told.recv()).await;
    follower.abort();
    assert!(told.is_err(), "the name of another program was told");
}

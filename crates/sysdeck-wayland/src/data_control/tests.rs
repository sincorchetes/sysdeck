// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};

use super::*;
use crate::testing::data_control::{Offering, Script, Told, start};

/// A program that keeps what it is told.
#[derive(Default)]
struct App {
    selection: Vec<Option<Offer>>,
    primary: Vec<Option<Offer>>,
    finished: bool,
}

impl DataControlHandler for App {
    fn selection(&mut self, offer: Option<Offer>) {
        self.selection.push(offer);
    }

    fn primary_selection(&mut self, offer: Option<Offer>) {
        self.primary.push(offer);
    }

    fn finished(&mut self) {
        self.finished = true;
    }
}

crate::delegate_data_control!(App);
wayland_client::delegate_noop!(App: ignore WlSeat);

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

struct Setup {
    app: App,
    queue: EventQueue<App>,
    device: Option<Device>,
    state: Option<DataControlState>,
    told: Receiver<Told>,
}

/// A program that follows the seat of a compositor that does what `script` says.
fn follow(script: Script) -> Setup {
    let (socket, told) = start(script);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, mut queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).unwrap();
    let state = DataControlState::bind(&globals, &handle).unwrap();
    let device = Some(state.device(&seat, &handle));
    let state = Some(state);
    let mut app = App::default();
    // The device is asked for, answered, and what it says is dispatched.
    queue.roundtrip(&mut app).unwrap();
    queue.roundtrip(&mut app).unwrap();
    Setup {
        app,
        queue,
        device,
        state,
        told,
    }
}

fn offering(types: &[&str], data: &[u8]) -> Offering {
    Offering {
        types: types.iter().map(|&mime| mime.to_owned()).collect(),
        data: data.to_vec(),
    }
}

fn selected(types: &[&str]) -> Script {
    Script {
        selection: Some(offering(types, b"copied")),
        ..Script::default()
    }
}

impl Setup {
    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }

    fn roundtrip(&mut self) {
        self.queue.roundtrip(&mut self.app).unwrap();
        self.queue.roundtrip(&mut self.app).unwrap();
    }
}

#[test]
fn the_selection_comes_with_its_types_in_order_and_what_is_asked_for_is_given() {
    let mut setup = follow(selected(&["text/plain", "text/html"]));
    let offer = setup.app.selection.pop().unwrap().unwrap();
    assert_eq!(offer.mime_types(), ["text/plain", "text/html"]);
    let (ours, theirs) = UnixStream::pair().unwrap();
    offer.receive("text/html", theirs.as_fd()).unwrap();
    setup.roundtrip();
    ours.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut got = [0; 6];
    (&ours).read_exact(&mut got).unwrap();
    assert_eq!(&got, b"copied");
    assert_eq!(setup.told(), [Told::Received("text/html".to_owned())]);
}

#[test]
fn a_type_that_was_not_offered_is_not_asked_for() {
    let mut setup = follow(selected(&["text/plain"]));
    let offer = setup.app.selection.pop().unwrap().unwrap();
    let (_, theirs) = UnixStream::pair().unwrap();
    assert_eq!(offer.receive("image/png", theirs.as_fd()), Err(NotOffered));
    setup.roundtrip();
    assert!(setup.told().is_empty());
}

#[test]
fn the_types_of_an_offer_are_bounded_and_have_no_repeats() {
    let long = "x".repeat(LONGEST_TYPE + 1);
    let exact = "y".repeat(LONGEST_TYPE);
    let many: Vec<String> = (0..MOST_TYPES * 2).map(|n| format!("type/{n}")).collect();
    let mut types: Vec<&str> = vec!["text/plain", "text/plain", &long, &exact];
    types.extend(many.iter().map(String::as_str));
    let mut setup = follow(selected(&types));
    let kept = setup.app.selection.pop().unwrap().unwrap().mime_types();
    assert_eq!(kept.len(), MOST_TYPES);
    assert_eq!(kept[0], "text/plain");
    assert_eq!(kept[1], exact);
    assert!(!kept.contains(&long));
    assert_eq!(kept.iter().filter(|mime| *mime == "text/plain").count(), 1);
}

#[test]
fn no_selection_is_told_as_nothing() {
    let setup = follow(Script::default());
    assert!(matches!(setup.app.selection.as_slice(), [None]));
}

#[test]
fn the_primary_selection_is_told_apart_from_the_clipboard() {
    let script = Script {
        primary: Some(offering(&["text/plain"], b"x")),
        ..selected(&["text/html"])
    };
    let setup = follow(script);
    let [Some(clipboard)] = setup.app.selection.as_slice() else {
        panic!("one selection");
    };
    let [Some(primary)] = setup.app.primary.as_slice() else {
        panic!("one primary");
    };
    assert_eq!(clipboard.mime_types(), ["text/html"]);
    assert_eq!(primary.mime_types(), ["text/plain"]);
}

#[test]
fn offers_that_never_become_a_selection_are_destroyed_beyond_a_few() {
    let script = Script {
        unselected: 20,
        ..selected(&["text/plain"])
    };
    let setup = follow(script);
    // 20 waited and the selection made 21: 13 were over the limit and the oldest went.
    let gone = setup.told();
    assert_eq!(gone.len(), 21 - MOST_WAITING);
    assert!(gone.iter().all(|told| *told == Told::OfferDestroyed));
    assert!(matches!(setup.app.selection.as_slice(), [Some(_)]));
}

#[test]
fn dropping_an_offer_or_the_device_tells_the_compositor() {
    let mut setup = follow(selected(&["text/plain"]));
    drop(setup.app.selection.pop());
    drop(setup.device.take());
    setup.roundtrip();
    let told = setup.told();
    assert!(told.contains(&Told::OfferDestroyed), "{told:?}");
    assert!(told.contains(&Told::DeviceDestroyed), "{told:?}");
}

#[test]
fn the_end_of_the_device_is_told() {
    let script = Script {
        finish: true,
        ..Script::default()
    };
    assert!(follow(script).app.finished);
}

#[test]
fn dropping_the_manager_tells_the_compositor() {
    let mut setup = follow(Script::default());
    drop(setup.state.take());
    setup.roundtrip();
    assert!(setup.told().contains(&Told::ManagerDestroyed));
}

#[test]
fn the_offers_still_waiting_when_the_device_goes_are_destroyed_with_it() {
    let script = Script {
        unselected: 3,
        ..selected(&["text/plain"])
    };
    let mut setup = follow(script);
    drop(setup.app.selection.pop());
    drop(setup.device.take());
    setup.roundtrip();
    let destroyed = setup
        .told()
        .into_iter()
        .filter(|told| *told == Told::OfferDestroyed)
        .count();
    // The one that was the selection, which was dropped, and the three that waited.
    assert_eq!(destroyed, 4);
}

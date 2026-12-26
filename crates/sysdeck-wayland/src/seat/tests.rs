// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, EventQueue};

use super::pointer::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, MOST_EVENTS};
use super::*;
use crate::compositor::{CompositorHandler, CompositorState};
use crate::registry::Globals;
use crate::testing::output::{Command, Control, Move, Told, start};

/// A program that keeps what it is told.
struct App {
    seats: SeatState,
    added: Vec<Capability>,
    removed: Vec<Capability>,
    frames: Vec<Vec<PointerEvent>>,
    gone: Vec<Seat>,
}

impl SeatHandler for App {
    fn new_capability(&mut self, _: &Seat, capability: Capability) {
        self.added.push(capability);
    }

    fn remove_capability(&mut self, _: &Seat, capability: Capability) {
        self.removed.push(capability);
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Seat, events: &[PointerEvent]) {
        self.frames.push(events.to_vec());
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &WlSurface, _: i32) {}
    fn frame(&mut self, _: &WlSurface, _: u32) {}
}

impl Globals for App {
    fn global_added(
        &mut self,
        registry: &wayland_client::protocol::wl_registry::WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<Self>,
    ) {
        self.seats.added(registry, name, interface, version, queue);
    }

    fn global_removed(&mut self, name: u32, _: &QueueHandle<Self>) {
        self.gone.extend(self.seats.removed(name));
    }
}

crate::delegate_registry!(App);
crate::delegate_seat!(App);
crate::delegate_pointer!(App);
crate::delegate_compositor!(App);

struct Setup {
    app: App,
    queue: EventQueue<App>,
    compositor: CompositorState,
    control: Control,
    told: Receiver<Told>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn seat(&self) -> Seat {
        self.app.seats.seats().next().unwrap().clone()
    }

    /// The first seat's pointer, asked for after the seat said that it has one.
    fn pointer(&mut self) -> (Pointer, WlSurface) {
        self.control.send(Command::SeatsCan(1));
        let surface = self.compositor.create_surface(&self.queue.handle());
        self.roundtrip();
        let pointer = self.seat().get_pointer(&self.queue.handle());
        self.roundtrip();
        (pointer, surface)
    }

    fn pointer_does(&self, movement: Move) {
        self.control.send(Command::Pointer(movement));
    }
}

fn setup() -> Setup {
    let (socket, control, told) = start(Vec::new());
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let compositor = CompositorState::bind(&globals, &handle).unwrap();
    let seats = SeatState::new(&globals, &handle);
    let mut setup = Setup {
        app: App {
            seats,
            added: Vec::new(),
            removed: Vec::new(),
            frames: Vec::new(),
            gone: Vec::new(),
        },
        queue,
        compositor,
        control,
        told,
    };
    setup.roundtrip();
    setup
}

#[test]
fn what_a_seat_can_do_is_told_as_it_gains_it_and_loses_it() {
    let mut setup = setup();
    assert_eq!(setup.app.seats.seats().count(), 1);
    assert!(setup.seat().capabilities().is_empty());
    setup.control.send(Command::SeatsCan(1 | 2));
    setup.roundtrip();
    assert_eq!(setup.app.added, [Capability::Pointer, Capability::Keyboard]);
    assert_eq!(
        setup.seat().capabilities(),
        [Capability::Pointer, Capability::Keyboard]
    );
    // The pointer goes and a touch screen comes; the keyboard stays and is not told again.
    setup.control.send(Command::SeatsCan(2 | 4));
    setup.roundtrip();
    assert_eq!(setup.app.removed, [Capability::Pointer]);
    assert_eq!(
        setup.app.added,
        [Capability::Pointer, Capability::Keyboard, Capability::Touch]
    );
}

#[test]
fn a_seat_that_is_plugged_in_later_is_taken_and_one_that_goes_is_given_back_and_released() {
    let mut setup = setup();
    setup.control.send(Command::AddSeat(7));
    setup.roundtrip();
    let before: Vec<_> = setup.app.seats.seats().cloned().collect();
    assert_eq!(before.len(), 2);
    setup.control.send(Command::RemoveSeat(0));
    setup.roundtrip();
    // The seat that went is the first, and the second is the one that is left.
    assert_eq!(setup.app.gone, [before[0].clone()]);
    let left: Vec<_> = setup.app.seats.seats().cloned().collect();
    assert_eq!(left, [before[1].clone()]);
    let told: Vec<_> = setup.told.try_iter().collect();
    assert!(told.contains(&Told::SeatReleased), "{told:?}");
}

#[test]
fn no_more_seats_than_the_most_are_kept() {
    let mut setup = setup();
    for _ in 0..MOST_SEATS + 4 {
        setup.control.send(Command::AddSeat(7));
    }
    setup.roundtrip();
    assert_eq!(setup.app.seats.seats().count(), MOST_SEATS);
}

#[test]
fn the_pointer_tells_where_it_enters_and_what_its_buttons_do_a_step_at_a_time() {
    let mut setup = setup();
    let (_pointer, surface) = setup.pointer();
    setup.roundtrip();
    for movement in [
        Move::Enter(0, 10.0, 20.0),
        Move::Motion(11.0, 21.0),
        Move::Button(BTN_LEFT, true),
        Move::Button(BTN_LEFT, false),
        Move::Leave,
        Move::Frame,
    ] {
        setup.pointer_does(movement);
    }
    setup.roundtrip();
    assert_eq!(setup.app.frames.len(), 1, "told together at the frame");
    let events = &setup.app.frames[0];
    let kinds: Vec<_> = events
        .iter()
        .map(|event| match event.kind {
            PointerEventKind::Enter { .. } => "enter",
            PointerEventKind::Motion { .. } => "motion",
            PointerEventKind::Press { button, .. } if button == BTN_LEFT => "press",
            PointerEventKind::Release { button, .. } if button == BTN_LEFT => "release",
            PointerEventKind::Leave { .. } => "leave",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["enter", "motion", "press", "release", "leave"]);
    assert!(events.iter().all(|event| event.surface == surface));
    assert_eq!(events[0].position, (10.0, 20.0));
    assert_eq!(events[1].position, (11.0, 21.0));
    assert_eq!(events[2].position, (11.0, 21.0));
}

#[test]
fn the_codes_of_the_buttons_are_those_of_the_kernel() {
    assert_eq!((BTN_LEFT, BTN_RIGHT, BTN_MIDDLE), (0x110, 0x111, 0x112));
}

#[test]
fn a_run_of_motions_is_told_as_the_last_and_a_flood_of_buttons_in_parts_with_none_lost() {
    let mut setup = setup();
    let (_pointer, _surface) = setup.pointer();
    setup.pointer_does(Move::Enter(0, 0.0, 0.0));
    for n in 0..200 {
        setup.pointer_does(Move::Motion(f64::from(n), 0.0));
    }
    setup.pointer_does(Move::Frame);
    for _ in 0..(MOST_EVENTS * 2) {
        setup.pointer_does(Move::Button(BTN_RIGHT, true));
    }
    setup.pointer_does(Move::Frame);
    setup.roundtrip();
    let counts: Vec<_> = setup.app.frames.iter().map(Vec::len).collect();
    // The enter and the last motion; then the buttons, in parts that are never bigger than the most.
    assert_eq!(counts[0], 2);
    assert!(counts[1..].iter().all(|count| *count <= MOST_EVENTS));
    assert_eq!(counts[1..].iter().sum::<usize>(), MOST_EVENTS * 2);
    assert_eq!(setup.app.frames[0][1].position, (199.0, 0.0));
}

#[test]
fn what_a_pointer_does_with_no_surface_under_it_is_not_told() {
    let mut setup = setup();
    let (_pointer, _surface) = setup.pointer();
    setup.pointer_does(Move::Motion(5.0, 5.0));
    setup.pointer_does(Move::Button(BTN_LEFT, true));
    setup.pointer_does(Move::Frame);
    setup.roundtrip();
    assert!(setup.app.frames.is_empty());
}

#[test]
fn dropping_a_pointer_lets_it_go() {
    let mut setup = setup();
    let (pointer, _surface) = setup.pointer();
    assert!(pointer.as_proxy().is_alive());
    drop(pointer);
    setup.roundtrip();
    let told: Vec<_> = setup.told.try_iter().collect();
    assert!(told.contains(&Told::PointerReleased), "{told:?}");
}

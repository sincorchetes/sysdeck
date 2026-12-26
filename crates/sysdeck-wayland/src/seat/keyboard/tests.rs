// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, EventQueue};

use super::*;
use crate::compositor::{CompositorHandler, CompositorState};
use crate::registry::Globals;
use crate::seat::{Capability, SeatHandler, SeatState};
use crate::testing::output::{Command, Control, KeyMove, Told, start};

mod text;
use text::{KEY_A, KEY_ESC, KEY_LEFTSHIFT, KEYMAP, file};

/// A program that keeps what it is told.
struct App {
    seats: SeatState,
    keyboards: Keyboards,
    pressed: Vec<KeyEvent>,
    released: Vec<KeyEvent>,
    modifiers: Vec<Modifiers>,
    entered: Vec<WlSurface>,
    left: Vec<WlSurface>,
    repeats: Vec<RepeatInfo>,
}

impl SeatHandler for App {
    fn new_capability(&mut self, _: &Seat, _: Capability) {}
    fn remove_capability(&mut self, _: &Seat, _: Capability) {}
}

impl KeyboardHandler for App {
    fn keyboards(&mut self) -> &mut Keyboards {
        &mut self.keyboards
    }

    fn enter(&mut self, _: &Seat, surface: &WlSurface) {
        self.entered.push(surface.clone());
    }

    fn leave(&mut self, _: &Seat, surface: &WlSurface) {
        self.left.push(surface.clone());
    }

    fn press_key(&mut self, _: &Seat, event: KeyEvent) {
        self.pressed.push(event);
    }

    fn release_key(&mut self, _: &Seat, event: KeyEvent) {
        self.released.push(event);
    }

    fn update_modifiers(&mut self, _: &Seat, modifiers: Modifiers) {
        self.modifiers.push(modifiers);
    }

    fn repeat_info(&mut self, _: &Seat, info: RepeatInfo) {
        self.repeats.push(info);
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
        self.seats.removed(name);
    }
}

crate::delegate_registry!(App);
crate::delegate_seat!(App);
crate::delegate_keyboard!(App);
crate::delegate_compositor!(App);

struct Setup {
    app: App,
    queue: EventQueue<App>,
    compositor: CompositorState,
    control: Control,
    told: Receiver<Told>,
    asked: Vec<Keyboard>,
}

impl Setup {
    fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn keyboard(&mut self) -> &Keyboard {
        self.control.send(Command::SeatsCan(2));
        self.roundtrip();
        let seat = self.app.seats.seats().next().unwrap().clone();
        self.asked.push(seat.get_keyboard(&self.queue.handle()));
        self.roundtrip();
        self.asked.last().unwrap()
    }

    fn does(&self, movement: KeyMove) {
        self.control.send(Command::Keyboard(movement));
    }

    /// A keyboard with the keymap of the tests, on a surface.
    fn ready(&mut self) -> WlSurface {
        self.keyboard();
        let surface = self.compositor.create_surface(&self.queue.handle());
        self.roundtrip();
        let size = u32::try_from(file().len()).unwrap();
        self.does(KeyMove::Keymap(file(), size, 1));
        self.does(KeyMove::Enter(0));
        self.roundtrip();
        surface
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
            keyboards: Keyboards::new(),
            pressed: Vec::new(),
            released: Vec::new(),
            modifiers: Vec::new(),
            entered: Vec::new(),
            left: Vec::new(),
            repeats: Vec::new(),
        },
        queue,
        compositor,
        control,
        told,
        asked: Vec::new(),
    };
    setup.roundtrip();
    setup
}

mod keymaps;
mod keys;

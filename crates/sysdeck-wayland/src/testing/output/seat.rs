// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The seats of the compositor of the test: they come and go, say what they can do, and have a
//! pointer that does what the test says.

use rustix::fs::{MemfdFlags, memfd_create};
use std::os::fd::AsFd;
use wayland_server::protocol::{
    wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
    wl_pointer::{self, ButtonState, WlPointer},
    wl_seat::{self, Capability, WlSeat},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::{Compositor, Told};

/// What the test makes the pointers do.
#[derive(Debug, Clone, Copy)]
pub enum Move {
    /// Enters the surface (counting from 0) at this place.
    Enter(usize, f64, f64),
    Leave,
    Motion(f64, f64),
    Button(u32, bool),
    Frame,
}

impl GlobalDispatch<WlSeat, usize> for Compositor {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlSeat>,
        index: &usize,
        data: &mut DataInit<'_, Self>,
    ) {
        let seat = data.init(new, ());
        seat.capabilities(state.capabilities);
        state.seats.push((*index, seat));
    }
}

impl Dispatch<WlSeat, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlSeat,
        request: wl_seat::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_seat::Request::GetPointer { id } => state.pointers.push(data.init(id, ())),
            wl_seat::Request::GetKeyboard { id } => state.keyboards.push(data.init(id, ())),
            wl_seat::Request::Release => {
                let _ = state.told.send(Told::SeatReleased);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlPointer,
        request: wl_pointer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_pointer::Request::Release) {
            let _ = state.told.send(Told::PointerReleased);
        }
    }
}

impl Compositor {
    /// A seat comes (with the version that it offers).
    pub(super) fn add_seat(&mut self, handle: &DisplayHandle, version: u32) {
        let index = self.seat_ids.len();
        let id = handle.create_global::<Compositor, WlSeat, usize>(version, index);
        self.seat_ids.push(Some(id));
    }

    pub(super) fn remove_seat(&mut self, handle: &DisplayHandle, index: usize) {
        if let Some(id) = self.seat_ids.get_mut(index).and_then(Option::take) {
            handle.remove_global::<Compositor>(id);
        }
    }

    /// What the seats can do, from now on and now.
    pub(super) fn seats_can(&mut self, bits: u32) {
        self.capabilities = Capability::from_bits_truncate(bits);
        for (_, seat) in &self.seats {
            seat.capabilities(self.capabilities);
        }
    }

    pub(super) fn pointers_do(&mut self, movement: Move) {
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        for pointer in &self.pointers {
            match movement {
                Move::Enter(surface, x, y) => {
                    if let Some(surface) = self.surfaces.get(surface) {
                        pointer.enter(serial, surface, x, y);
                        self.focus = Some(surface.clone());
                    }
                }
                Move::Leave => {
                    if let Some(surface) = self.focus.take() {
                        pointer.leave(serial, &surface);
                    }
                }
                Move::Motion(x, y) => pointer.motion(serial, x, y),
                Move::Button(button, pressed) => {
                    let state = if pressed {
                        ButtonState::Pressed
                    } else {
                        ButtonState::Released
                    };
                    pointer.button(serial, serial, button, state);
                }
                Move::Frame => {
                    if pointer.version() >= 5 {
                        pointer.frame();
                    }
                }
            }
        }
    }
}

/// What the test makes the keyboards do.
#[derive(Debug, Clone)]
pub enum KeyMove {
    /// Gives a keymap: the bytes of the file, the size that is said of it, and the number of its
    /// format (`1` is the text format, `0` is no keymap).
    Keymap(Vec<u8>, u32, u32),
    /// Enters the surface (counting from 0), and leaves.
    Enter(usize),
    Leave,
    Key(u32, bool),
    /// Depressed, latched and locked modifiers, and the group.
    Modifiers(u32, u32, u32, u32),
    /// How a key is repeated: a rate and a delay, as the protocol says them (signed).
    Repeat(i32, i32),
}

impl Compositor {
    pub(super) fn keyboards_do(&mut self, movement: KeyMove) {
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        for keyboard in &self.keyboards {
            match &movement {
                KeyMove::Keymap(bytes, size, format) => {
                    let file = std::fs::File::from(
                        memfd_create("keymap", MemfdFlags::CLOEXEC).expect("a memory file"),
                    );
                    std::io::Write::write_all(&mut &file, bytes).expect("written");
                    let format = match format {
                        1 => KeymapFormat::XkbV1,
                        _ => KeymapFormat::NoKeymap,
                    };
                    keyboard.keymap(format, file.as_fd(), *size);
                }
                KeyMove::Enter(surface) => {
                    if let Some(surface) = self.surfaces.get(*surface) {
                        keyboard.enter(serial, surface, Vec::new());
                        self.focus = Some(surface.clone());
                    }
                }
                KeyMove::Leave => {
                    if let Some(surface) = self.focus.take() {
                        keyboard.leave(serial, &surface);
                    }
                }
                KeyMove::Key(code, pressed) => {
                    let state = if *pressed {
                        KeyState::Pressed
                    } else {
                        KeyState::Released
                    };
                    keyboard.key(serial, serial, *code, state);
                }
                KeyMove::Modifiers(depressed, latched, locked, group) => {
                    keyboard.modifiers(serial, *depressed, *latched, *locked, *group);
                }
                KeyMove::Repeat(rate, delay) => keyboard.repeat_info(*rate, *delay),
            }
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlKeyboard,
        request: wl_keyboard::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_keyboard::Request::Release) {
            let _ = state.told.send(Told::KeyboardReleased);
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The keyboard of a seat: which key was pressed, what it means in the layout in use, and the
//! modifiers that are held (`docs/design/wayland-client.md`, "The keyboard").
//!
//! The keymap is read with a limit and compiled by `libxkbcommon` through the wrapper `xkbcommon`, which
//! is used without its `wayland` feature (no mapped memory, no `unsafe fn`). Its objects are not
//! thread-safe, so they live in a `Keyboards` that the program owns. The repetition of a key is not
//! made here: the program is told how fast (`repeat_info`) and moves it with its own timer.

mod events;
mod keyboards;
mod keymap;

pub use keyboards::{Keyboards, MOST_KEYBOARDS};
pub use keymap::MOST_KEYMAP;
pub use xkbcommon::xkb::Keysym;

use wayland_client::protocol::{wl_keyboard::WlKeyboard, wl_surface::WlSurface};
use wayland_client::{Dispatch, Proxy, QueueHandle};

use super::Seat;

/// A key that was pressed or released.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEvent {
    pub time: u32,
    /// The code of the key as the compositor says it (that of evdev).
    pub raw_code: u32,
    /// What it is in the layout in use, with the modifiers that are held: `Keysym::NoSymbol` if there is not
    /// exactly one.
    pub keysym: Keysym,
    /// The text that it makes, if it makes one character.
    pub utf8: Option<String>,
}

/// The modifiers that are held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub caps_lock: bool,
    pub logo: bool,
    pub num_lock: bool,
}

/// How a key that is kept pressed is repeated. The program makes the repetition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatInfo {
    /// The keys a second; `0` is no repetition.
    pub rate: u32,
    /// The milliseconds that a key is held before it repeats.
    pub delay: u32,
}

/// The fastest repetition that is told, in keys a second, and the longest wait, in milliseconds: what
/// the compositor says beyond is cut.
pub const MOST_RATE: u32 = 1000;
pub const MOST_DELAY: u32 = 10_000;

/// The program that is told of the keys.
pub trait KeyboardHandler: Sized {
    /// The keymaps and state of the keyboards, which the program owns.
    fn keyboards(&mut self) -> &mut Keyboards;

    /// The keyboard is on this surface now.
    fn enter(&mut self, _seat: &Seat, _surface: &WlSurface) {}

    /// The keyboard left this surface.
    fn leave(&mut self, _seat: &Seat, _surface: &WlSurface) {}

    fn press_key(&mut self, seat: &Seat, event: KeyEvent);

    fn release_key(&mut self, seat: &Seat, event: KeyEvent);

    /// The modifiers that are held changed.
    fn update_modifiers(&mut self, seat: &Seat, modifiers: Modifiers);

    /// How a key that is held is repeated. The compositor says it when the keyboard is asked for.
    fn repeat_info(&mut self, _seat: &Seat, _info: RepeatInfo) {}
}

/// A keyboard that was asked for. Dropping it lets it go.
pub struct Keyboard(WlKeyboard);

impl Keyboard {
    /// The object of the protocol: what `Keyboards` is asked about it.
    pub fn as_proxy(&self) -> &WlKeyboard {
        &self.0
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        if self.0.version() >= 3 {
            self.0.release();
        }
    }
}

/// The user data of a keyboard: its seat.
pub struct KeyboardData {
    seat: Seat,
}

impl KeyboardData {
    pub(super) fn seat(&self) -> &Seat {
        &self.seat
    }
}

impl Seat {
    /// The keyboard of the seat, which it must be able to give (`Capability::Keyboard`).
    pub fn get_keyboard<D>(&self, queue: &QueueHandle<D>) -> Keyboard
    where
        D: Dispatch<WlKeyboard, KeyboardData> + 'static,
    {
        Keyboard(
            self.0
                .get_keyboard(queue, KeyboardData { seat: self.clone() }),
        )
    }
}

#[cfg(test)]
mod tests;

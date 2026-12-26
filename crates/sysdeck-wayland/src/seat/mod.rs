// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wl_seat`: the devices that a person uses (a pointer, a keyboard) and what they do
//! (`docs/design/wayland-client.md`).
//!
//! This part has the seats, what each can do (`Capability`) and the pointer. The keyboard, which needs a
//! keymap, is the next part.

mod data;
mod events;
pub mod keyboard;
pub mod pointer;

pub use data::SeatData;
pub use keyboard::{Keyboard, KeyboardData, KeyboardHandler};
pub use pointer::{Pointer, PointerData, PointerEvent, PointerEventKind, PointerHandler};

use wayland_client::globals::GlobalList;
use wayland_client::protocol::{wl_registry::WlRegistry, wl_seat::WlSeat};
use wayland_client::{Dispatch, Proxy, QueueHandle};

use crate::places::{Place, Places};

/// The most seats that are kept at once: a machine has one, a few with several people at it.
pub const MOST_SEATS: usize = 8;

/// The version that is bound: 5 has `frame` for the pointer and `release`, and 7 is the last.
const MOST_VERSION: u32 = 7;

/// What a seat can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    Pointer,
    Keyboard,
    Touch,
}

/// A seat of the compositor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Seat(WlSeat);

impl Seat {
    /// The object of the protocol.
    pub fn as_proxy(&self) -> &WlSeat {
        &self.0
    }

    /// What it can do now.
    pub fn capabilities(&self) -> Vec<Capability> {
        self.0
            .data::<SeatData>()
            .map(SeatData::now)
            .unwrap_or_default()
    }
}

/// The program that is told of what each seat can do (a seat that is there already says it at once,
/// so the program is told when it asks to be, with `SeatState::seats`).
pub trait SeatHandler: Sized {
    /// The seat can do this now: a pointer was plugged in. Ask for it (`Seat::get_pointer`).
    fn new_capability(&mut self, seat: &Seat, capability: Capability);

    /// The seat cannot do this any more: what was asked for of it (a `Pointer`) is not to be used.
    fn remove_capability(&mut self, seat: &Seat, capability: Capability);
}

struct Listed {
    name: u32,
    seat: Seat,
    _place: Place,
}

/// The seats that are there.
pub struct SeatState {
    seats: Vec<Listed>,
    places: Places,
}

impl SeatState {
    /// Binds the seats that the compositor has now.
    pub fn new<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Self
    where
        D: Dispatch<WlSeat, SeatData> + SeatHandler + 'static,
    {
        let mut state = Self {
            seats: Vec::new(),
            places: Places::new(MOST_SEATS),
        };
        let announced: Vec<_> = globals.contents().with_list(|list| {
            list.iter()
                .filter(|global| global.interface == "wl_seat")
                .map(|global| (global.name, global.version))
                .collect()
        });
        for (name, version) in announced {
            state.bind(globals.registry(), name, version, queue);
        }
        state
    }

    /// A global was added: binds it if it is a seat that can be kept. Whether it was taken.
    pub fn added<D>(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<D>,
    ) -> bool
    where
        D: Dispatch<WlSeat, SeatData> + SeatHandler + 'static,
    {
        interface == "wl_seat" && self.bind(registry, name, version, queue)
    }

    fn bind<D>(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        version: u32,
        queue: &QueueHandle<D>,
    ) -> bool
    where
        D: Dispatch<WlSeat, SeatData> + SeatHandler + 'static,
    {
        if self.seats.iter().any(|listed| listed.name == name) {
            return false;
        }
        let Some(place) = self.places.take() else {
            return false;
        };
        let seat = registry.bind(name, version.min(MOST_VERSION), queue, SeatData::default());
        self.seats.push(Listed {
            name,
            seat: Seat(seat),
            _place: place,
        });
        true
    }

    /// A global was removed: if it was a seat, it is let go and given back, so that what was asked
    /// of it (its pointer) can be let go too.
    pub fn removed(&mut self, name: u32) -> Option<Seat> {
        let place = self.seats.iter().position(|listed| listed.name == name)?;
        let listed = self.seats.remove(place);
        if listed.seat.0.version() >= 5 {
            listed.seat.0.release();
        }
        Some(listed.seat)
    }

    /// The seats that are there.
    pub fn seats(&self) -> impl Iterator<Item = &Seat> {
        self.seats.iter().map(|listed| &listed.seat)
    }
}

/// What `delegate_seat!` delegates to.
pub struct SeatEvents;

/// Makes a program the one that `wl_seat` talks to: `delegate_seat!(State)`.
#[macro_export]
macro_rules! delegate_seat {
    ($state:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_seat::WlSeat: $crate::seat::SeatData
        ] => $crate::seat::SeatEvents);
    };
}

/// Makes a program the one that the pointers talk to: `delegate_pointer!(State)`.
#[macro_export]
macro_rules! delegate_pointer {
    ($state:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_pointer::WlPointer: $crate::seat::PointerData
        ] => $crate::seat::SeatEvents);
    };
}

/// Makes a program the one that the keyboards talk to: `delegate_keyboard!(State)`.
#[macro_export]
macro_rules! delegate_keyboard {
    ($state:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_keyboard::WlKeyboard: $crate::seat::KeyboardData
        ] => $crate::seat::SeatEvents);
    };
}

#[cfg(test)]
mod tests;

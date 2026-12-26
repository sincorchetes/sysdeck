// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The pointer of a seat: where it is, and what its buttons do.

use std::sync::{Mutex, MutexGuard, PoisonError};

use wayland_client::protocol::{
    wl_pointer::{self, ButtonState, WlPointer},
    wl_surface::WlSurface,
};
use wayland_client::{Dispatch, Proxy, QueueHandle, WEnum};

use super::Seat;

/// The codes of the buttons that a mouse has (those of the kernel, `linux/input-event-codes.h`).
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;

/// The most events that are kept to be told together. A pointer that does more than this in one frame
/// has them told in parts: none is lost, and memory does not grow.
pub const MOST_EVENTS: usize = 64;

/// What happened to the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEventKind {
    Enter { serial: u32 },
    Leave { serial: u32 },
    Motion { time: u32 },
    Press { time: u32, button: u32, serial: u32 },
    Release { time: u32, button: u32, serial: u32 },
}

/// An event of the pointer: on which surface, where in it, and what it was.
#[derive(Debug, Clone, PartialEq)]
pub struct PointerEvent {
    pub surface: WlSurface,
    /// Where it is in the surface, in its own units.
    pub position: (f64, f64),
    pub kind: PointerEventKind,
}

/// The program that is told of the pointer. What a pointer does in a step (a `frame`) is told together.
pub trait PointerHandler: Sized {
    fn pointer_frame(&mut self, seat: &Seat, events: &[PointerEvent]);
}

/// A pointer that was asked for. Dropping it lets it go.
pub struct Pointer(WlPointer);

impl Pointer {
    /// The object of the protocol.
    pub fn as_proxy(&self) -> &WlPointer {
        &self.0
    }
}

impl Drop for Pointer {
    fn drop(&mut self) {
        if self.0.version() >= 3 {
            self.0.release();
        }
    }
}

impl Seat {
    /// The pointer of the seat, which it must be able to give (`Capability::Pointer`).
    pub fn get_pointer<D>(&self, queue: &QueueHandle<D>) -> Pointer
    where
        D: Dispatch<WlPointer, PointerData> + 'static,
    {
        Pointer(self.0.get_pointer(queue, PointerData::new(self.clone())))
    }
}

/// The user data of a pointer: its seat, the surface that it is on and where, and what it did since the
/// last frame.
pub struct PointerData {
    seat: Seat,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    focus: Option<WlSurface>,
    position: (f64, f64),
    pending: Vec<PointerEvent>,
}

impl PointerData {
    fn new(seat: Seat) -> Self {
        Self {
            seat,
            state: Mutex::default(),
        }
    }

    pub(super) fn seat(&self) -> &Seat {
        &self.seat
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // What was written whole is still good if the holder panicked.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in what the pointer said: the groups of events that are now to be told. They are told
    /// at the `frame`, or at once if the compositor is too old to have one, or when there are too many.
    pub(super) fn apply(
        &self,
        event: wl_pointer::Event,
        has_frame: bool,
    ) -> Vec<Vec<PointerEvent>> {
        let mut state = self.lock();
        let mut told = Vec::new();
        let ends_a_step = matches!(event, wl_pointer::Event::Frame);
        if let Some(event) = state.event_of(event) {
            state.add(event);
            if state.pending.len() >= MOST_EVENTS {
                told.push(std::mem::take(&mut state.pending));
            }
        }
        if (ends_a_step || !has_frame) && !state.pending.is_empty() {
            told.push(std::mem::take(&mut state.pending));
        }
        told
    }
}

impl State {
    /// The event of the pointer that this one says, if it is about a surface that it is on.
    fn event_of(&mut self, event: wl_pointer::Event) -> Option<PointerEvent> {
        use wl_pointer::Event;
        let (surface, kind) = match event {
            Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                self.focus = Some(surface.clone());
                self.position = (surface_x, surface_y);
                (surface, PointerEventKind::Enter { serial })
            }
            Event::Leave { serial, surface } => {
                self.focus = None;
                (surface, PointerEventKind::Leave { serial })
            }
            Event::Motion {
                time,
                surface_x,
                surface_y,
            } => {
                self.position = (surface_x, surface_y);
                (self.focus.clone()?, PointerEventKind::Motion { time })
            }
            Event::Button {
                serial,
                time,
                button,
                state,
            } => {
                let kind = match state {
                    WEnum::Value(ButtonState::Pressed) => PointerEventKind::Press {
                        time,
                        button,
                        serial,
                    },
                    WEnum::Value(ButtonState::Released) => PointerEventKind::Release {
                        time,
                        button,
                        serial,
                    },
                    _ => return None,
                };
                (self.focus.clone()?, kind)
            }
            _ => return None,
        };
        Some(PointerEvent {
            surface,
            position: self.position,
            kind,
        })
    }

    /// Keeps the event; a motion after a motion of the same surface replaces it (only where the pointer
    /// ended is of use).
    fn add(&mut self, event: PointerEvent) {
        let replaces = matches!(event.kind, PointerEventKind::Motion { .. })
            && self.pending.last().is_some_and(|last| {
                matches!(last.kind, PointerEventKind::Motion { .. })
                    && last.surface == event.surface
            });
        if replaces {
            self.pending.pop();
        }
        self.pending.push(event);
    }
}

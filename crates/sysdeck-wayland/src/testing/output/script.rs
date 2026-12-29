// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the test asks of the compositor, and what it is told.

use std::sync::mpsc::Sender;

use super::layer;

/// A screen of the compositor of the test.
#[derive(Debug, Clone)]
pub struct Spec {
    pub name: String,
    pub description: String,
    pub make: String,
    pub model: String,
    pub scale: i32,
    pub position: (i32, i32),
    pub millimeters: (i32, i32),
    /// The version of `wl_output` that the compositor offers.
    pub version: u32,
    /// Every mode it says, with whether it is the current one.
    pub modes: Vec<(i32, i32, i32, bool)>,
}

impl Spec {
    /// A screen of this name with a mode of 1920 by 1080.
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            description: format!("the screen {name}"),
            make: "make".to_owned(),
            model: "model".to_owned(),
            scale: 1,
            position: (0, 0),
            millimeters: (600, 340),
            version: 4,
            modes: vec![(1920, 1080, 60_000, true)],
        }
    }
}

/// What the test asks of the compositor while it runs.
#[derive(Debug)]
pub enum Command {
    /// A screen is plugged in.
    Add(Spec),
    /// The screen that was added in this place (counting from 0) is plugged out.
    Remove(usize),
    /// That surface (counting from 0) enters that screen, or leaves it.
    Enter(usize, usize),
    Leave(usize, usize),
    /// The compositor says that this is the scale that suits that surface (version 6).
    Prefer(usize, i32),
    /// The frame callbacks of that surface are answered, at this time.
    FrameDone(usize, u32),
    /// That layer (counting from 0) is told how big it is to be; and that layer is closed.
    Configure(usize, u32, u32),
    Close(usize),
    /// That window (counting from 0) is told its size and states (numbers of the protocol), and then
    /// the serial that completes it; only the size and states; only the serial; asked to close; and
    /// every window base is pinged with this serial.
    XdgConfigure(usize, (i32, i32), Vec<u32>),
    XdgSays(usize, (i32, i32), Vec<u32>),
    XdgComplete(usize),
    XdgClose(usize),
    XdgPing(u32),
    /// A seat comes, at this version of `wl_seat`; the seat (counting from 0) goes.
    AddSeat(u32),
    RemoveSeat(usize),
    /// What the seats can do now (the bits of `wl_seat.capability`: 1 pointer, 2 keyboard, 4 touch).
    SeatsCan(u32),
    /// What the pointers do.
    Pointer(super::seat::Move),
    /// What the keyboards do.
    Keyboard(super::seat::KeyMove),
    /// That buffer (counting from 0 among those not destroyed) is released.
    Release(usize),
    /// That screen is of another scale.
    Rescale(usize, i32),
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// The program let a screen go (`release`): its name.
    Released(String),
    /// A surface was told to be drawn at this scale of buffer.
    BufferScale(i32),
    /// A region was given this rectangle, and was let go.
    RegionAdded(i32, i32, i32, i32),
    RegionDestroyed,
    /// What was asked of a layer.
    Layer(layer::Asked),
    /// The layer shell itself was let go.
    LayerShellDestroyed,
    /// What was asked of a window, or answered to its base.
    Xdg(super::xdg::XdgAsked),
    /// A surface was committed, or let go.
    Committed,
    /// A surface was given an input region (or the whole of it again).
    InputRegion(bool),
    SurfaceDestroyed,
    /// A pool was made with this many bytes, grew to this many, was let go.
    Pool(i32),
    PoolResized(i32),
    PoolDestroyed,
    /// A buffer was made (and what its memory held), attached to a surface (where it starts), let go.
    Buffer(super::shm::Made),
    Attached(i32),
    /// What the memory of a buffer held as it was attached, and a part of a surface said to have
    /// changed (`damage_buffer`).
    Seen(super::shm::Made),
    Damaged(i32, i32, i32, i32),
    BufferDestroyed(i32),
    /// A seat, or a pointer, was let go.
    SeatReleased,
    PointerReleased,
    KeyboardReleased,
}

/// How the test talks to the compositor.
pub struct Control(pub(super) Sender<Command>);

impl Control {
    pub fn send(&self, command: Command) {
        self.0.send(command).unwrap();
    }
}

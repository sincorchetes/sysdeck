// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a seat and its pointer say, turned into what the program is told.

use wayland_client::protocol::{
    wl_pointer::{self, WlPointer},
    wl_seat::{self, WlSeat},
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};

use super::{Capability, PointerData, PointerHandler, Seat, SeatData, SeatEvents, SeatHandler};

impl<D> Dispatch<WlSeat, SeatData, D> for SeatEvents
where
    D: Dispatch<WlSeat, SeatData> + SeatHandler,
{
    fn event(
        state: &mut D,
        seat: &WlSeat,
        event: wl_seat::Event,
        data: &SeatData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(said),
        } = event
        {
            let seat = Seat(seat.clone());
            let (added, removed): (Vec<Capability>, Vec<Capability>) = data.change(said);
            for capability in removed {
                state.remove_capability(&seat, capability);
            }
            for capability in added {
                state.new_capability(&seat, capability);
            }
        }
    }
}

impl<D> Dispatch<WlPointer, PointerData, D> for SeatEvents
where
    D: Dispatch<WlPointer, PointerData> + PointerHandler,
{
    fn event(
        state: &mut D,
        pointer: &WlPointer,
        event: wl_pointer::Event,
        data: &PointerData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        for told in data.apply(event, pointer.version() >= 5) {
            state.pointer_frame(data.seat(), &told);
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The device of a seat: it tells which offer is the selection.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
};

use super::DataControlState;
use super::offer::{Offer, OfferData};

/// The most offers that are kept waiting for the compositor to say which is the selection. A
/// compositor announces an offer, then says it is the selection; one that announces many and says
/// nothing has the oldest destroyed.
pub const MOST_WAITING: usize = 8;

/// What a program implements to be told of the selections.
pub trait DataControlHandler: Sized {
    /// The clipboard is now `offer`, or empty.
    fn selection(&mut self, offer: Option<Offer>);

    /// The primary selection (what is selected, without copying) is now `offer`, or empty. It only
    /// comes from a compositor with version 2 of the protocol.
    fn primary_selection(&mut self, offer: Option<Offer>);

    /// The device is of no use any more (the seat went, or another program took the control).
    fn finished(&mut self);
}

/// The user data of a device: the offers announced and not yet made a selection.
#[derive(Default)]
pub struct DeviceData {
    waiting: Mutex<VecDeque<ZwlrDataControlOfferV1>>,
}

impl DeviceData {
    /// A new offer was announced: it waits, and the oldest goes if there are too many.
    fn announce(&self, offer: ZwlrDataControlOfferV1) {
        let mut waiting = self.lock();
        waiting.push_back(offer);
        while waiting.len() > MOST_WAITING {
            if let Some(oldest) = waiting.pop_front() {
                oldest.destroy();
            }
        }
    }

    /// The offer that was said to be a selection, if it was one that waited.
    fn take(&self, offer: &ZwlrDataControlOfferV1) -> Option<Offer> {
        let mut waiting = self.lock();
        let place = waiting.iter().position(|waiting| waiting == offer)?;
        waiting.remove(place).map(Offer::new)
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<ZwlrDataControlOfferV1>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DeviceData {
    /// Destroys the offers that still wait. It is for the handle of the device to call when it goes,
    /// and not for a `Drop` of this data: the library drops the data of an object while it holds its
    /// own lock, and a request sent from there waits for that lock for ever.
    pub(super) fn release(&self) {
        for offer in self.lock().drain(..) {
            offer.destroy();
        }
    }
}

impl<D> Dispatch<ZwlrDataControlDeviceV1, DeviceData, D> for DataControlState
where
    D: Dispatch<ZwlrDataControlDeviceV1, DeviceData>
        + Dispatch<ZwlrDataControlOfferV1, OfferData>
        + DataControlHandler
        + 'static,
{
    event_created_child!(D, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, OfferData::default())
    ]);

    fn event(
        state: &mut D,
        _: &ZwlrDataControlDeviceV1,
        event: zwlr_data_control_device_v1::Event,
        devices: &DeviceData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use zwlr_data_control_device_v1::Event;
        match event {
            Event::DataOffer { id } => devices.announce(id),
            Event::Selection { id } => match id {
                None => state.selection(None),
                Some(id) => {
                    if let Some(offer) = devices.take(&id) {
                        state.selection(Some(offer));
                    }
                }
            },
            Event::PrimarySelection { id } => match id {
                None => state.primary_selection(None),
                Some(id) => {
                    if let Some(offer) = devices.take(&id) {
                        state.primary_selection(Some(offer));
                    }
                }
            },
            Event::Finished => state.finished(),
            _ => {}
        }
    }
}

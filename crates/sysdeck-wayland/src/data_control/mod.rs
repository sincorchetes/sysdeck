// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wlr-data-control`: to follow the clipboard of the session with no window, and to read what a
//! program copied (`docs/design/clipboard.md`).
//!
//! Only following and reading are here: no program of sysdeck offers a selection through this
//! protocol, so the source side is not written.

mod device;
mod offer;

pub use device::{DataControlHandler, DeviceData, MOST_WAITING};
pub use offer::{LONGEST_TYPE, MOST_TYPES, NotOffered, Offer, OfferData};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
};

/// The manager of data control of the compositor. Version 2 adds the primary selection; the
/// compositor may have only version 1.
pub struct DataControlState {
    manager: ZwlrDataControlManagerV1,
}

impl DataControlState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ZwlrDataControlManagerV1, ()> + 'static,
    {
        Ok(Self {
            manager: globals.bind(queue, 1..=2, ())?,
        })
    }

    /// The device that follows the selections of `seat`.
    pub fn device<D>(&self, seat: &WlSeat, queue: &QueueHandle<D>) -> Device
    where
        D: Dispatch<ZwlrDataControlDeviceV1, DeviceData> + 'static,
    {
        Device {
            object: self
                .manager
                .get_data_device(seat, queue, DeviceData::default()),
        }
    }
}

impl Drop for DataControlState {
    fn drop(&mut self) {
        self.manager.destroy();
    }
}

/// The device of a seat. Dropping it stops following.
pub struct Device {
    object: ZwlrDataControlDeviceV1,
}

impl Drop for Device {
    fn drop(&mut self) {
        if let Some(data) = self.object.data::<DeviceData>() {
            data.release();
        }
        self.object.destroy();
    }
}

impl<D> Dispatch<ZwlrDataControlManagerV1, (), D> for DataControlState
where
    D: Dispatch<ZwlrDataControlManagerV1, ()>,
{
    fn event(
        _: &mut D,
        _: &ZwlrDataControlManagerV1,
        _: <ZwlrDataControlManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        // The manager has no events.
    }
}

impl<D> Dispatch<ZwlrDataControlOfferV1, OfferData, D> for DataControlState
where
    D: Dispatch<ZwlrDataControlOfferV1, OfferData>,
{
    fn event(
        _: &mut D,
        _: &ZwlrDataControlOfferV1,
        event: zwlr_data_control_offer_v1::Event,
        data: &OfferData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = event {
            data.add(mime_type);
        }
    }
}

/// Makes a program the one that `DataControlState` talks to: `delegate_data_control!(State)`.
#[macro_export]
macro_rules! delegate_data_control {
    ($state:ty) => {
        $crate::delegate_data_control!(@one $state, zwlr_data_control_manager_v1::ZwlrDataControlManagerV1, ());
        $crate::delegate_data_control!(@one $state, zwlr_data_control_device_v1::ZwlrDataControlDeviceV1, $crate::data_control::DeviceData);
        $crate::delegate_data_control!(@one $state, zwlr_data_control_offer_v1::ZwlrDataControlOfferV1, $crate::data_control::OfferData);
    };
    (@one $state:ty, $module:ident :: $interface:ident, $data:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols_wlr::data_control::v1::client::$module::$interface: $data
        ] => $crate::data_control::DataControlState);
    };
}

#[cfg(test)]
mod tests;

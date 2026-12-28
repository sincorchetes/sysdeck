// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `wlr-data-control` and follows a script: it announces offers, says which is
//! the selection, gives what is asked of it, and tells the test what happened.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols_wlr::data_control::v1::server::{
    zwlr_data_control_device_v1::{self as device, ZwlrDataControlDeviceV1 as Device},
    zwlr_data_control_manager_v1::{self as manager, ZwlrDataControlManagerV1 as Manager},
    zwlr_data_control_offer_v1::{self as offer, ZwlrDataControlOfferV1 as Offer},
};
use wayland_server::protocol::wl_seat::{self, WlSeat};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

/// What the compositor offers: the types, and what it gives for any of them.
#[derive(Debug, Clone, Default)]
pub struct Offering {
    pub types: Vec<String>,
    pub data: Vec<u8>,
}

/// What the compositor does when a device is asked for, in this order.
#[derive(Debug, Clone, Default)]
pub struct Script {
    /// Offers announced and never made a selection, before the selection.
    pub unselected: usize,
    /// The offer that becomes the selection; `None` says that there is no selection.
    pub selection: Option<Offering>,
    /// The offer that becomes the primary selection.
    pub primary: Option<Offering>,
    /// Ends with `finished`.
    pub finish: bool,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// A type was asked for.
    Received(String),
    OfferDestroyed,
    DeviceDestroyed,
    ManagerDestroyed,
}

struct Compositor {
    script: Script,
    told: Sender<Told>,
}

struct Given(Vec<u8>);

fn announce(
    client: &Client,
    handle: &DisplayHandle,
    device: &Device,
    offering: &Offering,
) -> Offer {
    let offer = client
        .create_resource::<Offer, Given, Compositor>(
            handle,
            device.version(),
            Given(offering.data.clone()),
        )
        .unwrap();
    device.data_offer(&offer);
    for mime in &offering.types {
        offer.offer(mime.clone());
    }
    offer
}

impl GlobalDispatch<Manager, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Manager>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<Manager, ()> for Compositor {
    fn request(
        state: &mut Self,
        client: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        handle: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let id = match request {
            manager::Request::GetDataDevice { id, .. } => id,
            manager::Request::Destroy => {
                let _ = state.told.send(Told::ManagerDestroyed);
                return;
            }
            _ => return,
        };
        let device = data.init(id, ());
        for _ in 0..state.script.unselected {
            announce(client, handle, &device, &Offering::default());
        }
        match &state.script.selection {
            Some(offering) => {
                let offer = announce(client, handle, &device, offering);
                device.selection(Some(&offer));
            }
            None => device.selection(None),
        }
        if let Some(offering) = &state.script.primary {
            let offer = announce(client, handle, &device, offering);
            device.primary_selection(Some(&offer));
        }
        if state.script.finish {
            device.finished();
        }
    }
}

impl Dispatch<Device, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Device,
        request: device::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, device::Request::Destroy) {
            let _ = state.told.send(Told::DeviceDestroyed);
        }
    }
}

impl Dispatch<Offer, Given> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Offer,
        request: offer::Request,
        given: &Given,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            offer::Request::Receive { mime_type, fd } => {
                std::fs::File::from(fd).write_all(&given.0).unwrap();
                let _ = state.told.send(Told::Received(mime_type));
            }
            offer::Request::Destroy => {
                let _ = state.told.send(Told::OfferDestroyed);
            }
            _ => {}
        }
    }
}

impl GlobalDispatch<WlSeat, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlSeat>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<WlSeat, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlSeat,
        _: wl_seat::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that follows `script`, and what it is asked.
/// The seat is version 1, which is what a program that binds `1..=1` asks for.
pub fn start(script: Script) -> (UnixStream, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, Manager, _>(2, ());
    handle.create_global::<Compositor, WlSeat, _>(1, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor { script, told };
        loop {
            if display.dispatch_clients(&mut state).is_err() {
                return;
            }
            let _ = display.flush_clients();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    (client, heard)
}

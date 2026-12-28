// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `xdg-activation-v1` and follows a script: it answers each token that is asked
//! as it was told to, and tells the test what it was asked and what was activated.

use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wayland_protocols::xdg::activation::v1::server::{
    xdg_activation_token_v1::{self as token, XdgActivationTokenV1 as Token},
    xdg_activation_v1::{self as manager, XdgActivationV1 as Manager},
};
use wayland_server::protocol::{
    wl_compositor::{self, WlCompositor},
    wl_seat::{self, WlSeat},
    wl_surface::{self, WlSurface},
};
use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};

/// What the compositor answers to each token that is asked.
#[derive(Debug, Clone, Default)]
pub enum Answer {
    /// Nothing, ever.
    #[default]
    Silent,
    /// This token, once.
    Token(String),
    /// This token, twice.
    Twice(String),
}

/// What a request for a token said before it was committed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub serial: Option<u32>,
    pub app_id: Option<String>,
    pub surface: bool,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// A token was committed.
    Asked(Asked),
    /// A request for a token was let go.
    TokenDestroyed,
    /// A surface was asked to come forward, with this token.
    Activated(String),
    /// The manager itself was let go.
    ManagerDestroyed,
}

struct Compositor {
    answer: Answer,
    told: Sender<Told>,
}

macro_rules! global {
    ($interface:ty) => {
        impl GlobalDispatch<$interface, ()> for Compositor {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                new: New<$interface>,
                _: &(),
                data: &mut DataInit<'_, Self>,
            ) {
                data.init(new, ());
            }
        }
    };
}
global!(Manager);
global!(WlSeat);
global!(WlCompositor);

impl Dispatch<Manager, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            manager::Request::GetActivationToken { id } => {
                data.init(id, Mutex::new(Asked::default()));
            }
            manager::Request::Activate { token, .. } => {
                let _ = state.told.send(Told::Activated(token));
            }
            manager::Request::Destroy => {
                let _ = state.told.send(Told::ManagerDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<Token, Mutex<Asked>> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        object: &Token,
        request: token::Request,
        data: &Mutex<Asked>,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let mut asked = data.lock().unwrap();
        match request {
            token::Request::SetSerial { serial, .. } => asked.serial = Some(serial),
            token::Request::SetAppId { app_id } => asked.app_id = Some(app_id),
            token::Request::SetSurface { .. } => asked.surface = true,
            token::Request::Commit => {
                let _ = state.told.send(Told::Asked(asked.clone()));
                match state.answer.clone() {
                    Answer::Silent => {}
                    Answer::Token(text) => object.done(text),
                    Answer::Twice(text) => {
                        object.done(text.clone());
                        object.done(text);
                    }
                }
            }
            token::Request::Destroy => {
                let _ = state.told.send(Told::TokenDestroyed);
            }
            _ => {}
        }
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

impl Dispatch<WlCompositor, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_compositor::Request::CreateSurface { id } = request {
            data.init(id, ());
        }
    }
}

impl Dispatch<WlSurface, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlSurface,
        _: wl_surface::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that answers as `answer` says, and what it is asked.
pub fn start(answer: Answer) -> (UnixStream, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, WlSeat, _>(1, ());
    handle.create_global::<Compositor, WlCompositor, _>(1, ());
    handle.create_global::<Compositor, Manager, _>(1, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor { answer, told };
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

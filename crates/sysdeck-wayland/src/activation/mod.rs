// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `xdg-activation-v1`: to hand the focus to another program. The compositor gives a token for an
//! event (a click) and the program that asked passes it on, by the means it has (an environment
//! variable, a D-Bus call), to the one that must come forward; that one gives it back with
//! `activate`. The compositor decides whether the token is good: it may be refused with no way for us
//! to know.
//!
//! Everything that goes out in words has no zero inside and is bounded; every request is answered to
//! the program once, with the token or with nothing.

use std::sync::atomic::{AtomicBool, Ordering};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{wl_seat::WlSeat, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::activation::v1::client::{
    xdg_activation_token_v1::{self, XdgActivationTokenV1},
    xdg_activation_v1::XdgActivationV1,
};

use crate::places::{Place, Places};
use crate::text::cut;

/// The longest token that is given to the program or taken from it; a real one is a few dozen bytes.
pub const MOST_TOKEN: usize = 1024;
/// The longest `app_id` that is sent (an application id is a name of a desktop entry).
pub const MOST_APP_ID: usize = 255;
/// How many requests may wait for their token at once.
pub const MOST_PENDING: usize = 16;

/// The program that is told. `Tag` comes back with the answer to the request that carried it.
pub trait ActivationHandler: Sized {
    type Tag: Send + Sync + 'static;

    /// The answer to a request, told once: the token, or `None` if the compositor gave one that is
    /// empty or too long to be one.
    fn token(&mut self, tag: &Self::Tag, token: Option<String>);
}

/// What is told about the event that asks for a token; all of it is optional, and a compositor may
/// refuse a token that lacks the serial or the surface.
#[derive(Default)]
pub struct Request {
    /// The program that will be activated, if known: cut to `MOST_APP_ID`.
    pub app_id: Option<String>,
    /// The seat and the serial of the input event that asks.
    pub seat_and_serial: Option<(WlSeat, u32)>,
    /// The surface that asks.
    pub surface: Option<WlSurface>,
}

/// Why a request was not made. Nothing was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// `MOST_PENDING` requests are waiting already.
    TooMany,
    /// A word has a zero inside, which cannot go in a message.
    Zero,
    /// A token that is empty or longer than `MOST_TOKEN`.
    Token,
}

/// The manager of the compositor.
pub struct ActivationState {
    manager: XdgActivationV1,
    pending: Places,
}

impl ActivationState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<XdgActivationV1, ()> + 'static,
    {
        Ok(Self {
            manager: globals.bind(queue, 1..=1, ())?,
            pending: Places::new(MOST_PENDING),
        })
    }

    /// Asks for a token for `request`; `handler.token` is told with `tag` when the compositor answers.
    pub fn request_token<D>(
        &self,
        request: Request,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> Result<(), Refused>
    where
        D: ActivationHandler + Dispatch<XdgActivationTokenV1, Data<D::Tag>> + 'static,
    {
        let app_id = request.app_id.map(|id| cut(id, MOST_APP_ID));
        if app_id.as_deref().is_some_and(has_zero) {
            return Err(Refused::Zero);
        }
        let place = self.pending.take().ok_or(Refused::TooMany)?;
        let object = self.manager.get_activation_token(
            queue,
            Data {
                tag,
                answered: AtomicBool::new(false),
                _place: place,
            },
        );
        if let Some((seat, serial)) = &request.seat_and_serial {
            object.set_serial(*serial, seat);
        }
        if let Some(app_id) = app_id {
            object.set_app_id(app_id);
        }
        if let Some(surface) = &request.surface {
            object.set_surface(surface);
        }
        object.commit();
        Ok(())
    }

    /// Asks the compositor to bring `surface` forward with a token that another program gave.
    pub fn activate(&self, token: &str, surface: &WlSurface) -> Result<(), Refused> {
        if token.is_empty() || token.len() > MOST_TOKEN {
            return Err(Refused::Token);
        }
        if has_zero(token) {
            return Err(Refused::Zero);
        }
        self.manager.activate(token.to_owned(), surface);
        Ok(())
    }
}

fn has_zero(text: &str) -> bool {
    text.contains('\0')
}

impl Drop for ActivationState {
    fn drop(&mut self) {
        self.manager.destroy();
    }
}

/// The user data of a request: its tag, whether it was answered (a second answer is not told) and
/// the place it holds while it waits.
pub struct Data<T> {
    tag: T,
    answered: AtomicBool,
    _place: Place,
}

impl<D> Dispatch<XdgActivationV1, (), D> for ActivationState
where
    D: Dispatch<XdgActivationV1, ()>,
{
    fn event(
        _: &mut D,
        _: &XdgActivationV1,
        _: <XdgActivationV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        // The manager has no events.
    }
}

impl<D> Dispatch<XdgActivationTokenV1, Data<D::Tag>, D> for ActivationState
where
    D: Dispatch<XdgActivationTokenV1, Data<D::Tag>> + ActivationHandler,
{
    fn event(
        state: &mut D,
        object: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        data: &Data<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        let xdg_activation_token_v1::Event::Done { token } = event else {
            return;
        };
        if data.answered.swap(true, Ordering::AcqRel) {
            return;
        }
        let usable = !token.is_empty() && token.len() <= MOST_TOKEN;
        state.token(&data.tag, usable.then_some(token));
        object.destroy();
    }
}

/// Makes a program the one that `ActivationState` talks to: `delegate_activation!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_activation {
    ($state:ty, tag: $tag:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1: ()
        ] => $crate::activation::ActivationState);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::xdg::activation::v1::client::xdg_activation_token_v1::XdgActivationTokenV1: $crate::activation::Data<$tag>
        ] => $crate::activation::ActivationState);
    };
}

#[cfg(test)]
mod tests;

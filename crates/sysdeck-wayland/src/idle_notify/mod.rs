// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `ext-idle-notify-v1`: to be told when nobody has touched the machine for a while, and when somebody
//! is back (`docs/design/lock.md`). An application that inhibits idleness (a video) is respected by
//! the compositor, which is what decides.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

/// The program that is told. `Tag` is what it calls a notification by (what to do when it is due): it
/// comes back with each answer, so no table of objects is needed.
pub trait IdleNotifyHandler: Sized {
    type Tag: Send + Sync + 'static;

    /// Nobody touched the machine for the time that was asked. Told once until somebody is back.
    fn idled(&mut self, tag: &Self::Tag);

    /// Somebody is back after `idled`. Never told without it.
    fn resumed(&mut self, tag: &Self::Tag);
}

/// The notifier of the compositor.
pub struct IdleNotifierState {
    notifier: ExtIdleNotifierV1,
}

impl IdleNotifierState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ExtIdleNotifierV1, ()> + 'static,
    {
        Ok(Self {
            notifier: globals.bind(queue, 1..=1, ())?,
        })
    }

    /// Asks to be told when `seat` has had no input for `timeout`, up to a limit of about 49 days
    /// (what a `u32` of milliseconds holds). Dropping what it returns stops it.
    pub fn notify<D>(
        &self,
        seat: &WlSeat,
        timeout: Duration,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> Notification
    where
        D: IdleNotifyHandler + Dispatch<ExtIdleNotificationV1, Data<D::Tag>> + 'static,
    {
        let milliseconds = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        Notification {
            object: self.notifier.get_idle_notification(
                milliseconds,
                seat,
                queue,
                Data {
                    tag,
                    idle: AtomicBool::new(false),
                },
            ),
        }
    }
}

impl Drop for IdleNotifierState {
    fn drop(&mut self) {
        self.notifier.destroy();
    }
}

/// One wait for idleness. Dropping it takes it back.
pub struct Notification {
    object: ExtIdleNotificationV1,
}

impl Drop for Notification {
    fn drop(&mut self) {
        self.object.destroy();
    }
}

/// The user data of a notification: its tag, and whether it was told idle, so that what the
/// compositor repeats is not repeated to the program.
pub struct Data<T> {
    tag: T,
    idle: AtomicBool,
}

impl<D> Dispatch<ExtIdleNotifierV1, (), D> for IdleNotifierState
where
    D: Dispatch<ExtIdleNotifierV1, ()>,
{
    fn event(
        _: &mut D,
        _: &ExtIdleNotifierV1,
        _: <ExtIdleNotifierV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        // The notifier has no events.
    }
}

impl<D> Dispatch<ExtIdleNotificationV1, Data<D::Tag>, D> for IdleNotifierState
where
    D: Dispatch<ExtIdleNotificationV1, Data<D::Tag>> + IdleNotifyHandler,
{
    fn event(
        state: &mut D,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        data: &Data<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_idle_notification_v1::Event;
        match event {
            // Only a change is told: an `idled` after `idled`, or a `resumed` with no `idled`
            // before, is the compositor saying again what it said.
            Event::Idled if !data.idle.swap(true, Ordering::AcqRel) => state.idled(&data.tag),
            Event::Resumed if data.idle.swap(false, Ordering::AcqRel) => state.resumed(&data.tag),
            _ => {}
        }
    }
}

/// Makes a program the one that `IdleNotifierState` talks to: `delegate_idle_notify!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_idle_notify {
    ($state:ty, tag: $tag:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1: ()
        ] => $crate::idle_notify::IdleNotifierState);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::ExtIdleNotificationV1: $crate::idle_notify::Data<$tag>
        ] => $crate::idle_notify::IdleNotifierState);
    };
}

#[cfg(test)]
mod tests;

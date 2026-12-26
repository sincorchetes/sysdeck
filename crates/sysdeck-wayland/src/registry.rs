// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of its globals while the program runs: one is added (a screen that is
//! plugged in) or removed. The program says, in one place, which module takes each; there is no
//! hidden table.

use wayland_client::QueueHandle;
use wayland_client::protocol::wl_registry::WlRegistry;

/// The program that is told of the globals that come and go after the connection was made.
pub trait Globals: Sized {
    /// A global was added: offer it to every module that binds something.
    fn global_added(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<Self>,
    );

    /// A global was removed (`name` is the number it had when it was added).
    fn global_removed(&mut self, name: u32, queue: &QueueHandle<Self>);
}

/// Turns the events of the registry into calls of `Globals`.
pub fn dispatch<D: Globals>(
    state: &mut D,
    registry: &WlRegistry,
    event: wayland_client::protocol::wl_registry::Event,
    queue: &QueueHandle<D>,
) {
    use wayland_client::protocol::wl_registry::Event;
    match event {
        Event::Global {
            name,
            interface,
            version,
        } => state.global_added(registry, name, &interface, version, queue),
        Event::GlobalRemove { name } => state.global_removed(name, queue),
        _ => {}
    }
}

/// Makes a program the one that the registry talks to: `delegate_registry!(State)`.
#[macro_export]
macro_rules! delegate_registry {
    ($state:ty) => {
        impl
            $crate::reexports::wayland_client::Dispatch<
                $crate::reexports::wayland_client::protocol::wl_registry::WlRegistry,
                $crate::reexports::wayland_client::globals::GlobalListContents,
            > for $state
        {
            fn event(
                state: &mut Self,
                registry: &$crate::reexports::wayland_client::protocol::wl_registry::WlRegistry,
                event: $crate::reexports::wayland_client::protocol::wl_registry::Event,
                _: &$crate::reexports::wayland_client::globals::GlobalListContents,
                _: &$crate::reexports::wayland_client::Connection,
                queue: &$crate::reexports::wayland_client::QueueHandle<Self>,
            ) {
                $crate::registry::dispatch(state, registry, event, queue);
            }
        }
    };
}

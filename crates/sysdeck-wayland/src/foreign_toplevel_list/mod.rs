// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `ext-foreign-toplevel-list-v1`: the windows of the compositor, as it lists them to the programs
//! that may see the screen: what a capture of one window is made from (`docs/design/screencast.md`).
//! What it says is untrusted: the text is cut and the number of windows is bounded.

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};

use crate::places::Places;
use crate::text::cut;

/// The longest title, name of a program or identifier that is kept, in bytes (cut at a letter).
pub const LONGEST_TEXT: usize = 1024;

/// The most windows that are kept at once; the rest are destroyed and not told.
pub const MOST_TOPLEVELS: usize = 1024;

/// A window of the compositor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Toplevel(ExtForeignToplevelHandleV1);

impl Toplevel {
    /// The object of the protocol, for what takes it (a capture of this window).
    pub fn as_proxy(&self) -> &ExtForeignToplevelHandleV1 {
        &self.0
    }
}

/// The program that is told. A window is announced (`toplevel_added`), then it says what it is
/// (`identifier`, `title`, `app_id`, in any order, and again when they change), and `done` ends each
/// step. **The library destroys the handle right after `closed`.**
pub trait ForeignToplevelHandler: Sized {
    fn toplevel_added(&mut self, toplevel: &Toplevel);
    fn title(&mut self, toplevel: &Toplevel, title: String);
    fn app_id(&mut self, toplevel: &Toplevel, app_id: String);
    fn identifier(&mut self, toplevel: &Toplevel, identifier: String);
    fn done(&mut self, _toplevel: &Toplevel) {}
    fn closed(&mut self, toplevel: &Toplevel);
    /// The compositor will list no more windows (after the list was stopped, or it went).
    fn finished(&mut self) {}
}

/// The list of windows of the compositor. Dropping it stops the list: the compositor sends no more.
pub struct ForeignToplevelListState {
    list: ExtForeignToplevelListV1,
}

impl ForeignToplevelListState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ExtForeignToplevelListV1, ListData> + 'static,
    {
        Ok(Self {
            list: globals.bind(queue, 1..=1, ListData(Places::new(MOST_TOPLEVELS)))?,
        })
    }
}

impl Drop for ForeignToplevelListState {
    fn drop(&mut self) {
        self.list.stop();
    }
}

/// The user data of the list: the places for the windows.
pub struct ListData(Places);

/// The user data of a window: the place it holds, if it was admitted.
pub use crate::places::Admitted as Entry;

impl<D> Dispatch<ExtForeignToplevelListV1, ListData, D> for ForeignToplevelListState
where
    D: Dispatch<ExtForeignToplevelListV1, ListData>
        + Dispatch<ExtForeignToplevelHandleV1, Entry>
        + ForeignToplevelHandler
        + 'static,
{
    event_created_child!(D, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, Entry::default()),
    ]);

    fn event(
        state: &mut D,
        list: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        data: &ListData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_foreign_toplevel_list_v1::Event;
        match event {
            Event::Toplevel { toplevel } => {
                let admitted = toplevel
                    .data::<Entry>()
                    .is_some_and(|entry| entry.admit(data.0.take()));
                if admitted {
                    state.toplevel_added(&Toplevel(toplevel));
                } else {
                    toplevel.destroy();
                }
            }
            Event::Finished => {
                state.finished();
                list.destroy();
            }
            _ => {}
        }
    }
}

impl<D> Dispatch<ExtForeignToplevelHandleV1, Entry, D> for ForeignToplevelListState
where
    D: Dispatch<ExtForeignToplevelHandleV1, Entry> + ForeignToplevelHandler,
{
    fn event(
        state: &mut D,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        entry: &Entry,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_foreign_toplevel_handle_v1::Event;
        if !entry.is_admitted() {
            return;
        }
        let toplevel = Toplevel(handle.clone());
        match event {
            Event::Title { title } => state.title(&toplevel, cut(title, LONGEST_TEXT)),
            Event::AppId { app_id } => state.app_id(&toplevel, cut(app_id, LONGEST_TEXT)),
            Event::Identifier { identifier } => {
                state.identifier(&toplevel, cut(identifier, LONGEST_TEXT));
            }
            Event::Done => state.done(&toplevel),
            Event::Closed => {
                state.closed(&toplevel);
                handle.destroy();
            }
            _ => {}
        }
    }
}

/// Makes a program the one that `ForeignToplevelListState` talks to:
/// `delegate_foreign_toplevel_list!(State)`.
#[macro_export]
macro_rules! delegate_foreign_toplevel_list {
    ($state:ty) => {
        $crate::delegate_foreign_toplevel_list!(@one $state, ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1, $crate::foreign_toplevel_list::ListData);
        $crate::delegate_foreign_toplevel_list!(@one $state, ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1, $crate::foreign_toplevel_list::Entry);
    };
    (@one $state:ty, $module:ident :: $interface:ident, $data:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::foreign_toplevel_list::v1::client::$module::$interface: $data
        ] => $crate::foreign_toplevel_list::ForeignToplevelListState);
    };
}

#[cfg(test)]
mod tests;

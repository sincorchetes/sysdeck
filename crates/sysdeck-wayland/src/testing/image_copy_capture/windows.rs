// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The list of windows of the compositor of the test: one window, "w1".

pub(super) use wayland_protocols::ext::foreign_toplevel_list::v1::server::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1 as List;
use wayland_protocols::ext::foreign_toplevel_list::v1::server::{
    ext_foreign_toplevel_handle_v1::{self as handle, ExtForeignToplevelHandleV1 as Handle},
    ext_foreign_toplevel_list_v1::self as list,
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::Compositor;

/// What a window of the list is called by.
pub(super) struct Window(pub(super) String);

impl GlobalDispatch<List, ()> for Compositor {
    fn bind(
        _: &mut Self,
        handle: &DisplayHandle,
        client: &Client,
        new: New<List>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let list = data.init(new, ());
        let made = client
            .create_resource::<Handle, Window, Compositor>(
                handle,
                list.version(),
                Window("w1".into()),
            )
            .unwrap();
        list.toplevel(&made);
        made.identifier("w1".into());
        made.done();
    }
}

impl Dispatch<List, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &List,
        _: list::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<Handle, Window> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Handle,
        _: handle::Request,
        _: &Window,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

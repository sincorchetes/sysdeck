// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `ext-workspace-v1` and follows a script: it makes the groups and the
//! workspaces, tells their names and states, and tells the test what it was asked.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols::ext::workspace::v1::server::{
    ext_workspace_group_handle_v1::{self as group, ExtWorkspaceGroupHandleV1 as Group},
    ext_workspace_handle_v1::{self as workspace, ExtWorkspaceHandleV1 as Workspace, State},
    ext_workspace_manager_v1::{self as manager, ExtWorkspaceManagerV1 as Manager},
};
use wayland_server::protocol::wl_output::{self, WlOutput};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

/// A workspace that the compositor makes.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub name: String,
    pub active: bool,
    pub urgent: bool,
    pub hidden: bool,
}

/// What the compositor makes when the manager is bound: the groups, and every workspace in the
/// first group.
#[derive(Debug, Clone, Default)]
pub struct Script {
    pub groups: usize,
    pub workspaces: Vec<Spec>,
    /// The first workspace is removed, and then the first group, in a step of their own.
    pub then_remove: bool,
    /// The first group leaves the output it was put on, in a step of its own.
    pub then_leave_output: bool,
    /// Every workspace leaves the first group, in a step of its own.
    pub then_leave_all: bool,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    Committed,
    Stopped,
    /// A workspace was asked to be shown: its name.
    Activated(String),
    /// A workspace object was destroyed by the client: its name.
    WorkspaceDestroyed(String),
    GroupDestroyed,
}

struct Compositor {
    script: Script,
    told: Sender<Told>,
    manager: Option<Manager>,
    group: Option<Group>,
    output: Option<WlOutput>,
    entered: bool,
    workspaces: Vec<Workspace>,
}

struct Named(String);

impl Compositor {
    /// The first group is on the first output, once both are there.
    fn put_group_on_output(&mut self) {
        if let (Some(group), Some(output), false) = (&self.group, &self.output, self.entered) {
            group.output_enter(output);
            if self.script.then_leave_output {
                group.output_leave(output);
            }
            if let Some(manager) = &self.manager {
                manager.done();
            }
            self.entered = true;
        }
    }
}

impl GlobalDispatch<Manager, ()> for Compositor {
    fn bind(
        state: &mut Self,
        handle: &DisplayHandle,
        client: &Client,
        new: New<Manager>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let manager = data.init(new, ());
        for _ in 0..state.script.groups {
            let made = client
                .create_resource::<Group, (), Compositor>(handle, manager.version(), ())
                .unwrap();
            manager.workspace_group(&made);
            state.group.get_or_insert(made);
        }
        for spec in state.script.workspaces.clone() {
            let made = client
                .create_resource::<Workspace, Named, Compositor>(
                    handle,
                    manager.version(),
                    Named(spec.name.clone()),
                )
                .unwrap();
            manager.workspace(&made);
            made.name(spec.name.clone());
            let mut shown = State::empty();
            shown.set(State::Active, spec.active);
            shown.set(State::Urgent, spec.urgent);
            shown.set(State::Hidden, spec.hidden);
            made.state(shown);
            if let Some(group) = &state.group {
                group.workspace_enter(&made);
            }
            state.workspaces.push(made);
        }
        manager.done();
        if let (true, Some(group)) = (state.script.then_leave_all, &state.group) {
            for made in &state.workspaces {
                group.workspace_leave(made);
            }
            manager.done();
        }
        state.manager = Some(manager);
        if state.script.then_remove {
            if let (Some(first), Some(group)) = (state.workspaces.first(), &state.group) {
                group.workspace_leave(first);
            }
            if let Some(first) = state.workspaces.first() {
                first.removed();
            }
            if let Some(group) = &state.group {
                group.removed();
            }
            if let Some(manager) = &state.manager {
                manager.done();
            }
        }
        state.put_group_on_output();
    }
}

impl Dispatch<Manager, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let _ = match request {
            manager::Request::Commit => state.told.send(Told::Committed),
            manager::Request::Stop => state.told.send(Told::Stopped),
            _ => return,
        };
    }
}

impl Dispatch<Workspace, Named> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Workspace,
        request: workspace::Request,
        named: &Named,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let _ = match request {
            workspace::Request::Activate => state.told.send(Told::Activated(named.0.clone())),
            workspace::Request::Destroy => {
                state.told.send(Told::WorkspaceDestroyed(named.0.clone()))
            }
            _ => return,
        };
    }
}

impl Dispatch<Group, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Group,
        request: group::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, group::Request::Destroy) {
            let _ = state.told.send(Told::GroupDestroyed);
        }
    }
}

impl GlobalDispatch<WlOutput, ()> for Compositor {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        state.output = Some(data.init(new, ()));
        state.put_group_on_output();
    }
}

impl Dispatch<WlOutput, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that follows `script`, and what it is asked.
pub fn start(script: Script) -> (UnixStream, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, Manager, _>(1, ());
    handle.create_global::<Compositor, WlOutput, _>(4, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor {
            script,
            told,
            manager: None,
            group: None,
            output: None,
            entered: false,
            workspaces: Vec::new(),
        };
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

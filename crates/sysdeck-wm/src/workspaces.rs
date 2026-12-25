//! `ext-workspace-v1`, the list of workspaces, offered to the bar only: one group for each
//! screen, with all the workspaces in it, each said to be the one that screen shows, or empty
//! and so not worth showing. The bar can ask for one to be shown on the screen of its group.

use sysdeck_compositor::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_group_handle_v1::{
    self, ExtWorkspaceGroupHandleV1,
};
use sysdeck_compositor::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_handle_v1::{
    self, ExtWorkspaceHandleV1, State as Shown,
};
use sysdeck_compositor::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_manager_v1::{
    self, ExtWorkspaceManagerV1,
};
use sysdeck_compositor::reexports::wayland_server::backend::ClientId;
use sysdeck_compositor::reexports::wayland_server::{Client, DataInit, DisplayHandle, New};
use sysdeck_compositor::wayland::{Dispatch2, GlobalDispatch2};
use sysdeck_wm_tree::{OutputId, WorkspaceNumber};

use crate::layers::is_bar;
use crate::state::State;

mod panes;

/// Only the bar binds it, once.
const MOST_LISTS: usize = 4;

#[derive(Default)]
pub struct Workspaces {
    lists: Vec<List>,
    /// What the bar asked to show, and on which screen, until it says that is all it asks.
    asked: Option<(OutputId, WorkspaceNumber)>,
}

struct List {
    manager: ExtWorkspaceManagerV1,
    /// One for each screen.
    panes: Vec<Pane>,
}

/// The group of a screen, with the workspaces in it.
struct Pane {
    group: ExtWorkspaceGroupHandleV1,
    output: OutputId,
    handles: Vec<ExtWorkspaceHandleV1>,
    told: Vec<Shown>,
    /// The group was told which `wl_output` it is for.
    entered: bool,
}

pub struct Global;
pub struct Manager;
pub struct Group;
/// A workspace of the group of a screen.
pub struct Handle {
    number: WorkspaceNumber,
    output: OutputId,
}

impl Workspaces {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<State, ExtWorkspaceManagerV1, _>(1, Global);
        Self::default()
    }
}

impl GlobalDispatch2<ExtWorkspaceManagerV1, State> for Global {
    fn bind(
        &self,
        state: &mut State,
        _display: &DisplayHandle,
        _client: &Client,
        resource: New<ExtWorkspaceManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let manager = data_init.init(resource, Manager);
        if state.workspaces.lists.len() >= MOST_LISTS {
            manager.finished();
            return;
        }
        // The groups are made with the next turn of the loop, which tells the states too.
        state.workspaces.lists.push(List {
            manager,
            panes: Vec::new(),
        });
    }

    fn can_view(&self, client: &Client) -> bool {
        is_bar(client)
    }
}

impl Dispatch2<ExtWorkspaceManagerV1, State> for Manager {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        manager: &ExtWorkspaceManagerV1,
        request: ext_workspace_manager_v1::Request,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            ext_workspace_manager_v1::Request::Commit => {
                let asked = state.workspaces.asked.take();
                if let Some((output, number)) = asked.filter(|_| !state.lock.is_locked()) {
                    // The screen of the bar that was clicked is where it is shown.
                    state.desktop.focus_output(output);
                    state.desktop.show(number);
                    state.arrange();
                }
            }
            ext_workspace_manager_v1::Request::Stop => {
                state.workspaces.lists.retain(|l| l.manager != *manager);
                manager.finished();
            }
            _ => {}
        }
    }

    fn destroyed(&self, state: &mut State, _client: ClientId, manager: &ExtWorkspaceManagerV1) {
        state.workspaces.lists.retain(|l| l.manager != *manager);
    }
}

impl Dispatch2<ExtWorkspaceHandleV1, State> for Handle {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &ExtWorkspaceHandleV1,
        request: ext_workspace_handle_v1::Request,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        // The other requests are for what was not offered.
        if let ext_workspace_handle_v1::Request::Activate = request {
            state.workspaces.asked = Some((self.output, self.number));
        }
    }
}

impl Dispatch2<ExtWorkspaceGroupHandleV1, State> for Group {
    // Making workspaces was not offered, and destroying needs nothing from us.
    fn request(
        &self,
        _state: &mut State,
        _client: &Client,
        _resource: &ExtWorkspaceGroupHandleV1,
        _request: ext_workspace_group_handle_v1::Request,
        _display: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
    }
}

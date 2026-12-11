//! `ext-workspace-v1`, the list of workspaces, offered to the bar only: all of them from the
//! start, in one group, each said to be the one shown, or empty and so not worth showing. The
//! bar can ask for one to be shown.

use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_group_handle_v1::{
    self, ExtWorkspaceGroupHandleV1, GroupCapabilities,
};
use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_handle_v1::{
    self, ExtWorkspaceHandleV1, State as Shown, WorkspaceCapabilities,
};
use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_manager_v1::{
    self, ExtWorkspaceManagerV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, Resource};
use smithay::wayland::{Dispatch2, GlobalDispatch2};
use sysdeck_wm_tree::{WORKSPACES, WorkspaceNumber};

use crate::layers::is_bar;
use crate::state::State;

/// Only the bar binds it, once.
const MOST_LISTS: usize = 4;

#[derive(Default)]
pub struct Workspaces {
    lists: Vec<List>,
    /// What the bar asked to show, until it says that is all it asks.
    asked: Option<WorkspaceNumber>,
}

struct List {
    manager: ExtWorkspaceManagerV1,
    handles: Vec<ExtWorkspaceHandleV1>,
    told: Vec<Shown>,
}

pub struct Global;
pub struct Manager;
pub struct Group;
pub struct Handle(WorkspaceNumber);

impl Workspaces {
    pub fn new(display: &DisplayHandle) -> Self {
        display.create_global::<State, ExtWorkspaceManagerV1, _>(1, Global);
        Self::default()
    }
}

fn numbers() -> impl Iterator<Item = WorkspaceNumber> {
    (1..=WORKSPACES).filter_map(WorkspaceNumber::new)
}

/// How a workspace is told: an empty one that is not shown is hidden.
fn said(current: bool, occupied: bool) -> Shown {
    match (current, occupied) {
        (true, _) => Shown::Active,
        (false, true) => Shown::empty(),
        (false, false) => Shown::Hidden,
    }
}

impl State {
    fn workspace_states(&self) -> Vec<Shown> {
        let current = self.desktop.current();
        let screens = self.screen_ids();
        numbers()
            .map(|n| {
                // One on another screen is listed too, but only one is the active one.
                let seen = screens.iter().any(|s| self.desktop.shown_on(*s) == Some(n));
                said(n == current, seen || self.desktop.is_occupied(n))
            })
            .collect()
    }

    /// Tells the bar what changed since it was last told.
    pub fn tell_workspaces(&mut self) {
        if self.workspaces.lists.is_empty() {
            return;
        }
        let now = self.workspace_states();
        for list in &mut self.workspaces.lists {
            if list.told == now {
                continue;
            }
            for (at, (handle, state)) in list.handles.iter().zip(&now).enumerate() {
                if list.told.get(at) != Some(state) {
                    handle.state(*state);
                }
            }
            list.manager.done();
            list.told.clone_from(&now);
        }
    }
}

impl GlobalDispatch2<ExtWorkspaceManagerV1, State> for Global {
    fn bind(
        &self,
        state: &mut State,
        display: &DisplayHandle,
        client: &Client,
        resource: New<ExtWorkspaceManagerV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        let manager = data_init.init(resource, Manager);
        if state.workspaces.lists.len() >= MOST_LISTS {
            manager.finished();
            return;
        }
        match announce(&manager, display, client) {
            Ok(handles) => state.workspaces.lists.push(List {
                manager,
                handles,
                told: Vec::new(),
            }),
            Err(error) => eprintln!("sysdeck-wm: could not list the workspaces: {error}"),
        }
    }

    fn can_view(&self, client: &Client) -> bool {
        is_bar(client)
    }
}

/// The group and every workspace in it; their states follow with the next `done`.
fn announce(
    manager: &ExtWorkspaceManagerV1,
    display: &DisplayHandle,
    client: &Client,
) -> Result<Vec<ExtWorkspaceHandleV1>, smithay::reexports::wayland_server::backend::InvalidId> {
    let version = manager.version();
    let group =
        client.create_resource::<ExtWorkspaceGroupHandleV1, _, State>(display, version, Group)?;
    manager.workspace_group(&group);
    group.capabilities(GroupCapabilities::empty());
    numbers()
        .map(|number| {
            let handle = client.create_resource::<ExtWorkspaceHandleV1, _, State>(
                display,
                version,
                Handle(number),
            )?;
            manager.workspace(&handle);
            handle.name(number.get().to_string());
            handle.capabilities(WorkspaceCapabilities::Activate);
            group.workspace_enter(&handle);
            Ok(handle)
        })
        .collect()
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
                if let Some(number) = asked.filter(|_| !state.lock.is_locked()) {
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
            state.workspaces.asked = Some(self.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_workspace_that_is_not_shown_is_hidden() {
        assert_eq!(said(true, false), Shown::Active);
        assert_eq!(said(true, true), Shown::Active);
        assert_eq!(said(false, true), Shown::empty());
        assert_eq!(said(false, false), Shown::Hidden);
    }

    #[test]
    fn there_is_one_for_each_workspace_of_the_tree() {
        assert_eq!(numbers().count(), usize::from(WORKSPACES));
    }
}

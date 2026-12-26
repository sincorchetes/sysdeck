// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `ext-workspace-v1`: the workspaces of the compositor and the groups they are in (one group for
//! each screen, in sysdeck-wm), to show them and to ask for one (`docs/design/bar.md`).
//!
//! The handles that a program is given (`Workspace`, `Group`) are what the protocol calls its
//! objects, so they are what a program keys its tables by; the library destroys each one when the
//! compositor says it is removed, so the program has nothing to remember.

mod data;
mod events;
mod handler;

pub use data::{Entry, MOST_GROUPS, MOST_WORKSPACES, ManagerData};
pub use handler::{LONGEST_NAME, Status, WorkspaceHandler};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::{Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1,
    ext_workspace_handle_v1::ExtWorkspaceHandleV1, ext_workspace_manager_v1::ExtWorkspaceManagerV1,
};

/// A workspace of the compositor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Workspace(pub(super) ExtWorkspaceHandleV1);

impl Workspace {
    /// Asks to show it; it takes effect with `WorkspaceState::commit`.
    pub fn activate(&self) {
        self.0.activate();
    }
}

/// A group of workspaces: the screens it is shown on, and the workspaces that are in it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Group(pub(super) ExtWorkspaceGroupHandleV1);

/// The manager of workspaces of the compositor.
pub struct WorkspaceState {
    manager: ExtWorkspaceManagerV1,
}

impl WorkspaceState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ExtWorkspaceManagerV1, ManagerData> + 'static,
    {
        Ok(Self {
            manager: globals.bind(queue, 1..=1, ManagerData::default())?,
        })
    }

    /// Makes what was asked (`Workspace::activate`) happen.
    pub fn commit(&self) {
        self.manager.commit();
    }

    /// Asks for `workspace` to be shown, and sends it.
    pub fn show(&self, workspace: &Workspace) {
        workspace.activate();
        self.commit();
    }
}

impl Drop for WorkspaceState {
    fn drop(&mut self) {
        // After this the compositor sends `finished` and nothing else, and the program is not told.
        if self.manager.is_alive() {
            self.manager.stop();
        }
    }
}

/// Makes a program the one that `WorkspaceState` talks to: `delegate_workspace!(State)`.
#[macro_export]
macro_rules! delegate_workspace {
    ($state:ty) => {
        $crate::delegate_workspace!(@one $state, ext_workspace_manager_v1::ExtWorkspaceManagerV1, $crate::workspace::ManagerData);
        $crate::delegate_workspace!(@one $state, ext_workspace_handle_v1::ExtWorkspaceHandleV1, $crate::workspace::Entry);
        $crate::delegate_workspace!(@one $state, ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1, $crate::workspace::Entry);
    };
    (@one $state:ty, $module:ident :: $interface:ident, $data:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::workspace::v1::client::$module::$interface: $data
        ] => $crate::workspace::WorkspaceState);
    };
}

#[cfg(test)]
mod pure;
#[cfg(test)]
mod tests;

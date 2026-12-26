// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of the workspaces, turned into what the program is told.

use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

use super::data::{Entry, ManagerData};
use super::handler::{LONGEST_NAME, Status, WorkspaceHandler};
use super::{Group, Workspace, WorkspaceState};

/// `name` cut to at most `most` bytes, at the end of a letter.
pub(super) fn cut(mut name: String, most: usize) -> String {
    let end = name
        .char_indices()
        .map(|(start, letter)| start.saturating_add(letter.len_utf8()))
        .take_while(|end| *end <= most)
        .last()
        .unwrap_or(0);
    name.truncate(end);
    name
}

pub(super) fn status_of(state: WEnum<State>) -> Status {
    let state = match state {
        WEnum::Value(state) => state,
        WEnum::Unknown(bits) => State::from_bits_truncate(bits),
    };
    Status {
        active: state.contains(State::Active),
        urgent: state.contains(State::Urgent),
        hidden: state.contains(State::Hidden),
    }
}

/// Whether what the compositor says of a workspace or a group is to be told: it was admitted.
fn is_told(object: &impl Proxy) -> bool {
    object.data::<Entry>().is_some_and(Entry::is_admitted)
}

impl<D> Dispatch<ExtWorkspaceManagerV1, ManagerData, D> for WorkspaceState
where
    D: Dispatch<ExtWorkspaceManagerV1, ManagerData>
        + Dispatch<ExtWorkspaceGroupHandleV1, Entry>
        + Dispatch<ExtWorkspaceHandleV1, Entry>
        + WorkspaceHandler
        + 'static,
{
    event_created_child!(D, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, Entry::default()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, Entry::default()),
    ]);

    fn event(
        state: &mut D,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        data: &ManagerData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_workspace_manager_v1::Event;
        match event {
            Event::Workspace { workspace } => {
                let admitted = workspace
                    .data::<Entry>()
                    .is_some_and(|entry| entry.admit(data.workspaces.take()));
                if admitted {
                    state.workspace_added(&Workspace(workspace));
                } else {
                    workspace.destroy();
                }
            }
            Event::WorkspaceGroup { workspace_group } => {
                let admitted = workspace_group
                    .data::<Entry>()
                    .is_some_and(|entry| entry.admit(data.groups.take()));
                if admitted {
                    state.group_added(&Group(workspace_group));
                } else {
                    workspace_group.destroy();
                }
            }
            Event::Done => state.done(),
            _ => {}
        }
    }
}

impl<D> Dispatch<ExtWorkspaceHandleV1, Entry, D> for WorkspaceState
where
    D: Dispatch<ExtWorkspaceHandleV1, Entry> + WorkspaceHandler,
{
    fn event(
        state: &mut D,
        workspace: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        entry: &Entry,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_workspace_handle_v1::Event;
        if !entry.is_admitted() {
            return;
        }
        let handle = Workspace(workspace.clone());
        match event {
            Event::Name { name } => state.workspace_named(&handle, cut(name, LONGEST_NAME)),
            Event::State { state: shown } => state.workspace_status(&handle, status_of(shown)),
            Event::Removed => {
                state.workspace_removed(&handle);
                workspace.destroy();
            }
            _ => {}
        }
    }
}

impl<D> Dispatch<ExtWorkspaceGroupHandleV1, Entry, D> for WorkspaceState
where
    D: Dispatch<ExtWorkspaceGroupHandleV1, Entry> + WorkspaceHandler,
{
    fn event(
        state: &mut D,
        group: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        entry: &Entry,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_workspace_group_handle_v1::Event;
        if !entry.is_admitted() {
            return;
        }
        let handle = Group(group.clone());
        match event {
            Event::OutputEnter { output } => state.group_output_entered(&handle, output),
            Event::OutputLeave { output } => state.group_output_left(&handle, output),
            Event::WorkspaceEnter { workspace } if is_told(&workspace) => {
                state.group_workspace_entered(&handle, &Workspace(workspace));
            }
            Event::WorkspaceLeave { workspace } if is_told(&workspace) => {
                state.group_workspace_left(&handle, &Workspace(workspace));
            }
            Event::Removed => {
                state.group_removed(&handle);
                group.destroy();
            }
            _ => {}
        }
    }
}

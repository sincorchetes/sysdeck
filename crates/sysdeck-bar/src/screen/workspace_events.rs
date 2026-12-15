//! What the compositor says of the workspaces: one group for each screen, each with its own.

use smithay_client_toolkit::reexports::client::{
    Connection, Dispatch, QueueHandle, WEnum, event_created_child,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_group_handle_v1::{
    self, ExtWorkspaceGroupHandleV1,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::{
    self, ExtWorkspaceHandleV1, State,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_manager_v1::{
    self, ExtWorkspaceManagerV1,
};

use super::Bar;

impl Dispatch<ExtWorkspaceManagerV1, ()> for Bar {
    fn event(
        bar: &mut Self,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_manager_v1::Event::Workspace { workspace } => {
                bar.workspaces.add_workspace(workspace);
            }
            ext_workspace_manager_v1::Event::WorkspaceGroup { workspace_group } => {
                bar.workspaces.add_group(workspace_group);
            }
            // Everything that changed has been said.
            ext_workspace_manager_v1::Event::Done => bar.changed(),
            _ => {}
        }
    }

    event_created_child!(Bar, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for Bar {
    fn event(
        bar: &mut Self,
        workspace: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_handle_v1::Event::Name { name } => {
                bar.workspaces.name(workspace, &name);
            }
            ext_workspace_handle_v1::Event::State {
                state: WEnum::Value(state),
            } => bar.workspaces.state(
                workspace,
                state.contains(State::Active),
                state.contains(State::Hidden),
            ),
            ext_workspace_handle_v1::Event::Removed => {
                bar.workspaces.remove(workspace);
                workspace.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Bar {
    fn event(
        bar: &mut Self,
        group: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_group_handle_v1::Event::OutputEnter { output } => {
                bar.workspaces.set_output(group, Some(output));
            }
            ext_workspace_group_handle_v1::Event::OutputLeave { .. } => {
                bar.workspaces.set_output(group, None);
            }
            ext_workspace_group_handle_v1::Event::WorkspaceEnter { workspace } => {
                bar.workspaces.enter(group, &workspace);
            }
            ext_workspace_group_handle_v1::Event::WorkspaceLeave { workspace } => {
                bar.workspaces.leave(&workspace);
            }
            ext_workspace_group_handle_v1::Event::Removed => {
                bar.workspaces.remove_group(group);
                group.destroy();
            }
            _ => {}
        }
    }
}

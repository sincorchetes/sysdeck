//! What the compositor says of the workspaces: one group for each screen, each with its own.
//! The protocol is `sysdeck_client_toolkit::workspace`; what to keep of it is `Groups`.

use sysdeck_client_toolkit::delegate_workspace;
use sysdeck_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use sysdeck_client_toolkit::reexports::protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::ExtWorkspaceGroupHandleV1,
    ext_workspace_handle_v1::{ExtWorkspaceHandleV1, State},
};
use sysdeck_client_toolkit::workspace::WorkspaceHandler;

use super::Bar;

impl WorkspaceHandler for Bar {
    fn workspace_added(&mut self, workspace: ExtWorkspaceHandleV1) {
        self.workspaces.add_workspace(workspace);
    }

    fn group_added(&mut self, group: ExtWorkspaceGroupHandleV1) {
        self.workspaces.add_group(group);
    }

    fn workspace_name(&mut self, workspace: &ExtWorkspaceHandleV1, name: String) {
        self.workspaces.name(workspace, &name);
    }

    fn workspace_state(&mut self, workspace: &ExtWorkspaceHandleV1, state: State) {
        self.workspaces.state(
            workspace,
            state.contains(State::Active),
            state.contains(State::Hidden),
        );
    }

    fn workspace_removed(&mut self, workspace: &ExtWorkspaceHandleV1) {
        self.workspaces.remove(workspace);
        workspace.destroy();
    }

    fn group_output_enter(&mut self, group: &ExtWorkspaceGroupHandleV1, output: WlOutput) {
        self.workspaces.set_output(group, Some(output));
    }

    fn group_output_leave(&mut self, group: &ExtWorkspaceGroupHandleV1, _: WlOutput) {
        self.workspaces.set_output(group, None);
    }

    fn group_workspace_enter(
        &mut self,
        group: &ExtWorkspaceGroupHandleV1,
        workspace: &ExtWorkspaceHandleV1,
    ) {
        self.workspaces.enter(group, workspace);
    }

    fn group_workspace_leave(
        &mut self,
        _: &ExtWorkspaceGroupHandleV1,
        workspace: &ExtWorkspaceHandleV1,
    ) {
        self.workspaces.leave(workspace);
    }

    fn group_removed(&mut self, group: &ExtWorkspaceGroupHandleV1) {
        self.workspaces.remove_group(group);
        group.destroy();
    }

    // Everything that changed has been said.
    fn done(&mut self) {
        self.changed();
    }
}

delegate_workspace!(Bar);

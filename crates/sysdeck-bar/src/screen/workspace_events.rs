//! What the compositor says of the workspaces: one group for each screen, each with its own.
//! The protocol is `sysdeck_wayland::workspace`; what to keep of it is `Groups`.

use sysdeck_wayland::delegate_workspace;
use sysdeck_wayland::reexports::wayland_client::protocol::wl_output::WlOutput;
use sysdeck_wayland::workspace::{Group, Status, Workspace, WorkspaceHandler};

use super::Bar;

impl WorkspaceHandler for Bar {
    fn workspace_added(&mut self, workspace: &Workspace) {
        self.workspaces.add_workspace(workspace.clone());
    }

    fn group_added(&mut self, group: &Group) {
        self.workspaces.add_group(group.clone());
    }

    fn workspace_named(&mut self, workspace: &Workspace, name: String) {
        self.workspaces.name(workspace, &name);
    }

    fn workspace_status(&mut self, workspace: &Workspace, status: Status) {
        self.workspaces
            .state(workspace, status.active, status.hidden);
    }

    // The library destroys the object once it has been told.
    fn workspace_removed(&mut self, workspace: &Workspace) {
        self.workspaces.remove(workspace);
    }

    fn group_output_entered(&mut self, group: &Group, output: WlOutput) {
        self.workspaces.set_output(group, Some(output));
    }

    fn group_output_left(&mut self, group: &Group, _: WlOutput) {
        self.workspaces.set_output(group, None);
    }

    fn group_workspace_entered(&mut self, group: &Group, workspace: &Workspace) {
        self.workspaces.enter(group, workspace);
    }

    fn group_workspace_left(&mut self, _: &Group, workspace: &Workspace) {
        self.workspaces.leave(workspace);
    }

    fn group_removed(&mut self, group: &Group) {
        self.workspaces.remove_group(group);
    }

    // Everything that changed has been said.
    fn done(&mut self) {
        self.changed();
    }
}

delegate_workspace!(Bar);

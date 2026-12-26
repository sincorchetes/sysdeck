// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a program implements to be told of the workspaces.

use wayland_client::protocol::wl_output::WlOutput;

use super::{Group, Workspace};

/// The longest name of a workspace that is kept, in bytes: a longer one is cut (at a letter).
pub const LONGEST_NAME: usize = 255;

/// How a workspace is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Status {
    /// It is the one that is shown.
    pub active: bool,
    /// It asks to be looked at.
    pub urgent: bool,
    /// It is not to be listed.
    pub hidden: bool,
}

/// The program that is told. What it is told is already bounded: names are at most
/// `LONGEST_NAME` bytes, and no more than `MOST_WORKSPACES` workspaces and `MOST_GROUPS` groups
/// are kept. Everything that changed in one step is followed by `done`.
pub trait WorkspaceHandler: Sized {
    fn workspace_added(&mut self, workspace: &Workspace);
    fn group_added(&mut self, group: &Group);
    fn workspace_named(&mut self, workspace: &Workspace, name: String);
    fn workspace_status(&mut self, workspace: &Workspace, status: Status);
    /// It is gone: the object is destroyed by the library right after.
    fn workspace_removed(&mut self, workspace: &Workspace);
    fn group_output_entered(&mut self, group: &Group, output: WlOutput);
    fn group_output_left(&mut self, group: &Group, output: WlOutput);
    fn group_workspace_entered(&mut self, group: &Group, workspace: &Workspace);
    fn group_workspace_left(&mut self, group: &Group, workspace: &Workspace);
    /// It is gone: the object is destroyed by the library right after.
    fn group_removed(&mut self, group: &Group);
    fn done(&mut self);
}

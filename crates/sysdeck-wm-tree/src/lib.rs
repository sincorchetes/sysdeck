//! The windows of the window manager as i3 sees them: each workspace is a tree whose leaves are
//! windows and whose branches share their space as a row, a column, a stack or tabs.
//!
//! There are no graphics here. A compositor tells [`Desktop`] what appeared, went away or was
//! asked with the keyboard, and asks it where each visible window goes.

// A test that cannot go on should stop there.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::arithmetic_side_effects))]

mod arrange;
mod desktop;
mod geometry;
mod marks;
mod model;
mod motion;
mod node;
mod resize;
mod workspace;

pub use desktop::{Desktop, MAX_OUTPUTS, OutputId, Scratched, WorkspaceNumber};
pub use geometry::{Placement, Rect, Scene, Title};
pub use marks::MAX_MARKS;
pub use model::{Axis, Direction, Layout, Refused, WindowId};

/// The most windows there can be, in all the workspaces together.
pub const MAX_WINDOWS: usize = 256;
/// The most containers there can be one inside another.
pub const MAX_DEPTH: usize = 16;
/// How many workspaces there are.
pub const WORKSPACES: u8 = 10;

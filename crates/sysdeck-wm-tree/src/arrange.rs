//! Changes made where the focus is: a new window, a new container, another layout. They are
//! called on the top of a tree.

use crate::node::{Container, EVEN, Node};
use crate::{Axis, Layout, MAX_DEPTH, Refused, WindowId};

impl Container {
    /// Puts a window after the focused one, in its container, and gives it the focus.
    pub fn add_beside_focus(&mut self, window: WindowId) {
        let mut path = self.focus_path();
        let after = path.pop().map_or(0, |at| at.saturating_add(1));
        if let Some(container) = self.at_mut(&path) {
            container.insert(after, Node::Window(window));
        }
    }

    /// Puts the focused window in a container of its own, ordered along `axis`. A window that
    /// is already alone in one only has that one ordered anew.
    pub fn split_focused(&mut self, axis: Axis) -> Result<(), Refused> {
        let mut path = self.focus_path();
        let depth = path.len();
        let (Some(at), Some(container)) = (path.pop(), self.at_mut(&path)) else {
            return Ok(());
        };
        if container.children.len() == 1 {
            container.layout = Layout::split(axis);
            return Ok(());
        }
        if depth >= MAX_DEPTH {
            return Err(Refused::TooDeep);
        }
        if let Some(child) = container.children.get_mut(at)
            && let Node::Window(window) = *child
        {
            *child = Node::Container(Container {
                layout: Layout::split(axis),
                children: vec![Node::Window(window)],
                weights: vec![EVEN],
                focused: 0,
            });
        }
        Ok(())
    }

    pub fn set_focused_layout(&mut self, layout: Layout) {
        let mut path = self.focus_path();
        path.pop();
        if let Some(container) = self.at_mut(&path) {
            container.layout = layout;
        }
    }
}

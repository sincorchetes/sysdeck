//! Moving the focus, or the focused window, towards a side of the screen.

use std::mem;

use crate::node::{Container, EVEN, Node};
use crate::{Direction, Layout, MAX_DEPTH, Refused, WindowId};

/// Where a window can go from one of the containers around it.
enum Step {
    /// Change places with the window beside it.
    Swap { from: usize, to: usize },
    /// Go into the container beside it.
    Enter { from: usize, into: usize },
    /// Leave the containers it is in, to stand beside the branch it came from.
    Leave { branch: usize },
}

impl Container {
    /// Gives the focus to what is on that side, in the nearest container ordered that way.
    pub fn focus_towards(&mut self, direction: Direction) -> bool {
        let path = self.focus_path();
        for level in (0..path.len()).rev() {
            let (above, rest) = path.split_at(level.min(path.len()));
            let Some(container) = self.at_mut(above) else {
                continue;
            };
            let next = rest.first().and_then(|&at| container.beside(at, direction));
            if let Some(next) = next {
                container.focused = next;
                return true;
            }
        }
        false
    }

    /// Moves the focused window to that side. False if it is at the edge of the workspace and stays.
    pub fn move_towards(&mut self, direction: Direction) -> Result<bool, Refused> {
        let Some(window) = self.focused_window() else {
            return Ok(false);
        };
        let path = self.focus_path();
        for level in (0..path.len()).rev() {
            let (above, rest) = path.split_at(level.min(path.len()));
            let is_own_container = rest.len() == 1;
            let step = self.at_mut(above).and_then(|container| {
                let &at = rest.first()?;
                container.step(at, direction, is_own_container)
            });
            if let Some(step) = step {
                self.apply(above, step, window, direction);
                self.prune();
                return Ok(true);
            }
        }
        self.wrap_towards(window, direction)
    }

    fn beside(&self, at: usize, direction: Direction) -> Option<usize> {
        if self.layout.axis() != direction.axis() {
            return None;
        }
        let next = if direction.is_backwards() {
            at.checked_sub(1)?
        } else {
            at.checked_add(1)?
        };
        (next < self.children.len()).then_some(next)
    }

    fn step(&self, at: usize, direction: Direction, is_own_container: bool) -> Option<Step> {
        if self.layout.axis() != direction.axis() {
            return None;
        }
        if !is_own_container {
            return Some(Step::Leave { branch: at });
        }
        let next = self.beside(at, direction)?;
        Some(match self.children.get(next)? {
            Node::Window(_) => Step::Swap { from: at, to: next },
            Node::Container(_) => Step::Enter {
                from: at,
                into: next,
            },
        })
    }

    fn apply(&mut self, above: &[usize], step: Step, window: WindowId, direction: Direction) {
        let Some(container) = self.at_mut(above) else {
            return;
        };
        match step {
            // The two are neighbors, so taking one out and putting it where the other was
            // changes their places.
            // Each keeps its share of the space.
            Step::Swap { from, to } => {
                container.children.swap(from, to);
                container.weights.swap(from, to);
                container.focused = to;
            }
            Step::Enter { from, into } => container.enter(from, into, direction),
            Step::Leave { branch } => {
                container.remove_window(window);
                let after = usize::from(!direction.is_backwards());
                container.insert(branch.saturating_add(after), Node::Window(window));
            }
        }
    }

    /// Puts child `from` inside child `into`, on the side it arrives from.
    fn enter(&mut self, from: usize, into: usize, direction: Direction) {
        let Some(node) = self.take(from) else {
            return;
        };
        // They are neighbors: with one gone, the other is at the first of the two places.
        let into = from.min(into);
        if let Some(Node::Container(target)) = self.children.get_mut(into) {
            let index = if direction.is_backwards() {
                target.children.len()
            } else {
                0
            };
            target.insert(index, node);
            self.focused = into;
        }
    }

    /// No container is ordered that way: what is in the workspace goes together into one, and
    /// the window stands beside it. Called on the top of a tree only.
    fn wrap_towards(&mut self, window: WindowId, direction: Direction) -> Result<bool, Refused> {
        if self.layout.axis() == direction.axis() || self.window_count() < 2 {
            return Ok(false);
        }
        if self.depth() >= MAX_DEPTH {
            return Err(Refused::TooDeep);
        }
        self.remove_window(window);
        self.prune();
        let rest = Container {
            layout: self.layout,
            children: mem::take(&mut self.children),
            weights: mem::take(&mut self.weights),
            focused: self.focused,
        };
        self.layout = Layout::split(direction.axis());
        self.children = vec![Node::Container(rest)];
        self.weights = vec![EVEN];
        let index = usize::from(!direction.is_backwards());
        self.insert(index, Node::Window(window));
        Ok(true)
    }
}

//! A container and what is inside it. Each container remembers which child has the focus, so the
//! focused window is found by following those from the top.

use crate::{Layout, WindowId};

#[derive(Debug)]
pub(crate) enum Node {
    Window(WindowId),
    Container(Container),
}

/// A workspace is the container at the top of its tree. Only that one may be empty.
#[derive(Debug, Default)]
pub(crate) struct Container {
    pub layout: Layout,
    pub children: Vec<Node>,
    /// How much of the space each child has compared to the others, one per child.
    pub weights: Vec<u32>,
    pub focused: usize,
}

/// The share of a child that nothing has changed the size of.
pub(crate) const EVEN: u32 = 1000;

impl Container {
    pub fn focused_window(&self) -> Option<WindowId> {
        match self.children.get(self.focused)? {
            Node::Window(window) => Some(*window),
            Node::Container(inner) => inner.focused_window(),
        }
    }

    /// The child taken at each level from here to the focused window.
    pub fn focus_path(&self) -> Vec<usize> {
        let mut path = Vec::new();
        let mut container = Some(self);
        while let Some(current) = container {
            container = match current.children.get(current.focused) {
                Some(Node::Container(inner)) => {
                    path.push(current.focused);
                    Some(inner)
                }
                Some(Node::Window(_)) => {
                    path.push(current.focused);
                    None
                }
                None => None,
            };
        }
        path
    }

    /// The container reached by taking these children from here.
    pub fn at_mut(&mut self, path: &[usize]) -> Option<&mut Container> {
        path.iter().try_fold(self, |container, &index| {
            match container.children.get_mut(index)? {
                Node::Container(inner) => Some(inner),
                Node::Window(_) => None,
            }
        })
    }

    pub fn window_count(&self) -> usize {
        self.children
            .iter()
            .map(|child| match child {
                Node::Window(_) => 1,
                Node::Container(inner) => inner.window_count(),
            })
            .fold(0, usize::saturating_add)
    }

    /// How many containers are one inside another, this one included.
    pub fn depth(&self) -> usize {
        let inner = self.children.iter().map(|child| match child {
            Node::Window(_) => 0,
            Node::Container(inner) => inner.depth(),
        });
        inner.max().unwrap_or(0).saturating_add(1)
    }

    pub fn contains(&self, window: WindowId) -> bool {
        self.children.iter().any(|child| match child {
            Node::Window(id) => *id == window,
            Node::Container(inner) => inner.contains(window),
        })
    }

    /// Gives the focus to a window, if it is in here.
    pub fn focus_window(&mut self, window: WindowId) -> bool {
        let found = self.children.iter_mut().position(|child| match child {
            Node::Window(id) => *id == window,
            Node::Container(inner) => inner.focus_window(window),
        });
        if let Some(index) = found {
            self.focused = index;
        }
        found.is_some()
    }

    /// Adds a child at this place and gives it the focus.
    pub fn insert(&mut self, index: usize, node: Node) {
        let index = index.min(self.children.len());
        // A new child takes the share of an average one, so the others keep their proportions.
        self.weights.insert(index, self.average_weight());
        self.children.insert(index, node);
        self.focused = index;
    }

    /// Takes a child out. If it had the focus, the one before it gets it.
    pub fn take(&mut self, index: usize) -> Option<Node> {
        if index >= self.children.len() {
            return None;
        }
        if index <= self.focused {
            self.focused = self.focused.saturating_sub(1);
        }
        self.weights.remove(index);
        Some(self.children.remove(index))
    }

    fn average_weight(&self) -> u32 {
        let total: u64 = self.weights.iter().copied().map(u64::from).sum();
        let count = u64::try_from(self.weights.len()).unwrap_or(u64::MAX);
        total
            .checked_div(count)
            .and_then(|average| u32::try_from(average).ok())
            .map_or(EVEN, |average| average.max(1))
    }

    /// Takes a window out, wherever it is. It may leave empty containers: see [`Self::prune`].
    pub fn remove_window(&mut self, window: WindowId) -> bool {
        let here = |child: &Node| matches!(child, Node::Window(id) if *id == window);
        if let Some(index) = self.children.iter().position(here) {
            return self.take(index).is_some();
        }
        self.children.iter_mut().any(|child| match child {
            Node::Window(_) => false,
            Node::Container(inner) => inner.remove_window(window),
        })
    }

    /// Takes out the containers left with nothing inside.
    pub fn prune(&mut self) {
        let mut index = 0;
        while let Some(child) = self.children.get_mut(index) {
            let empty = match child {
                Node::Window(_) => false,
                Node::Container(inner) => {
                    inner.prune();
                    inner.children.is_empty()
                }
            };
            if empty {
                self.take(index);
            } else {
                index = index.saturating_add(1);
            }
        }
    }
}

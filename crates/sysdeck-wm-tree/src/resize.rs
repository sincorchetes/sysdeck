//! Changing how the space of a container is shared between its children, as the user drags an
//! edge of a window or asks with the keyboard. The children keep their order; only the weights
//! change, and no child gets less than a quarter of an even share.

use crate::node::Container;
use crate::{Axis, Direction, Layout, Rect};

impl Container {
    /// Moves the edge of the focused window on side `edge` by `pixels` (positive is right or
    /// down), in the nearest container that has a window on the other side of that edge. Whether
    /// there was such an edge: at the border of the screen there is none.
    /// `area` is where the whole tree is drawn.
    pub fn move_edge(&mut self, edge: Direction, pixels: i32, area: Rect) -> bool {
        let path = self.focus_path();
        for level in (0..path.len()).rev() {
            let above = path.get(..level).unwrap_or_default();
            let Some(&at) = path.get(level) else {
                continue;
            };
            let Some(length) = self.extent(above, area, edge.axis()) else {
                continue;
            };
            let Some(container) = self.at_mut(above) else {
                continue;
            };
            if let Some(first) = container.edge_between(at, edge) {
                container.shift(first, pixels, length);
                return true;
            }
        }
        false
    }

    /// The pair of children that the edge of child `at` on side `edge` lies between, named by
    /// the first of them. Only a row or a column has edges.
    fn edge_between(&self, at: usize, edge: Direction) -> Option<usize> {
        let splits = matches!(self.layout, Layout::SplitHorizontal | Layout::SplitVertical);
        if !splits || self.layout.axis() != edge.axis() {
            return None;
        }
        let first = if edge.is_backwards() {
            at.checked_sub(1)?
        } else {
            at
        };
        (first.checked_add(1)? < self.children.len()).then_some(first)
    }

    /// How many pixels long the container reached by `path` is along an axis, when the tree is
    /// drawn in `area`. Titles of stacked and tabbed containers are not taken off.
    fn extent(&self, path: &[usize], area: Rect, axis: Axis) -> Option<u32> {
        let mut container = self;
        let mut area = area;
        for &index in path {
            if matches!(
                container.layout,
                Layout::SplitHorizontal | Layout::SplitVertical
            ) {
                area = area.weighted_part(container.layout.axis(), index, &container.weights);
            }
            container = match container.children.get(index)? {
                crate::node::Node::Container(inner) => inner,
                crate::node::Node::Window(_) => return None,
            };
        }
        let length = match axis {
            Axis::Horizontal => area.width,
            Axis::Vertical => area.height,
        };
        (length > 0).then_some(length)
    }

    /// Moves the edge between children `first` and the one after it by `pixels` of `length`.
    fn shift(&mut self, first: usize, pixels: i32, length: u32) {
        let total: u64 = self.weights.iter().map(|&w| u64::from(w)).sum();
        let count = u64::try_from(self.weights.len()).unwrap_or(u64::MAX);
        let least = total
            .checked_div(count.saturating_mul(4))
            .unwrap_or(0)
            .max(1);
        let moved = u64::from(pixels.unsigned_abs())
            .saturating_mul(total)
            .checked_div(u64::from(length))
            .unwrap_or(0);
        let (grows, shrinks) = if pixels >= 0 {
            (first, first.saturating_add(1))
        } else {
            (first.saturating_add(1), first)
        };
        let (Some(&give), Some(&take)) = (self.weights.get(shrinks), self.weights.get(grows))
        else {
            return;
        };
        let moved = moved.min(u64::from(give).saturating_sub(least));
        let moved = u32::try_from(moved).unwrap_or(u32::MAX);
        if let Some(weight) = self.weights.get_mut(shrinks) {
            *weight = give.saturating_sub(moved);
        }
        if let Some(weight) = self.weights.get_mut(grows) {
            *weight = take.saturating_add(moved);
        }
    }
}

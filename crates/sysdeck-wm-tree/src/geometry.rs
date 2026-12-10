//! Where each window goes on a screen.

use crate::WindowId;
use crate::node::{Container, Node};
use crate::{Axis, Layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A window that is seen, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub window: WindowId,
    pub area: Rect,
    pub focused: bool,
}

impl Rect {
    /// Part `index` of `count` equal ones along an axis. The pixels left over go to the first
    /// parts, so the parts cover the whole of it.
    fn part(self, axis: Axis, index: u32, count: u32) -> Self {
        let length = match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        };
        let size = length.checked_div(count).unwrap_or(0);
        let left_over = length.checked_rem(count).unwrap_or(0);
        let start = size
            .saturating_mul(index)
            .saturating_add(index.min(left_over));
        let size = size.saturating_add(u32::from(index < left_over));
        match axis {
            Axis::Horizontal => Self {
                x: self.x.saturating_add_unsigned(start),
                width: size,
                ..self
            },
            Axis::Vertical => Self {
                y: self.y.saturating_add_unsigned(start),
                height: size,
                ..self
            },
        }
    }
}

impl Container {
    /// The windows seen inside `area`. `focused` says whether this container has the focus.
    pub fn place(&self, area: Rect, focused: bool, seen: &mut Vec<Placement>) {
        let count = u32::try_from(self.children.len()).unwrap_or(u32::MAX);
        for (index, child) in (0..count).zip(&self.children) {
            let has_focus = usize::try_from(index) == Ok(self.focused);
            let area = match self.layout {
                Layout::SplitHorizontal | Layout::SplitVertical => {
                    area.part(self.layout.axis(), index, count)
                }
                Layout::Stacking | Layout::Tabbed if has_focus => area,
                Layout::Stacking | Layout::Tabbed => continue,
            };
            let focused = focused && has_focus;
            match child {
                Node::Window(window) => seen.push(Placement {
                    window: *window,
                    area,
                    focused,
                }),
                Node::Container(inner) => inner.place(area, focused, seen),
            }
        }
    }
}

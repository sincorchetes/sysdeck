//! The arithmetic of rectangles. None of it overflows: sizes and places come from programs.

use crate::{Axis, Direction};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// How much of a floating window stays on the screen, to take hold of it.
const REACHABLE: u32 = 40;

impl Rect {
    /// Part `index` of `count` equal ones along an axis. The pixels left over go to the first
    /// parts, so the parts cover the whole of it.
    pub(super) fn part(self, axis: Axis, index: u32, count: u32) -> Self {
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
        self.slice(axis, start, size)
    }

    /// Part `index` of the length along an axis, as large as its weight is of all of them. The
    /// parts cover the whole of it, and equal weights give what [`Self::part`] gives.
    pub(crate) fn weighted_part(self, axis: Axis, index: usize, weights: &[u32]) -> Self {
        let count = u32::try_from(weights.len()).unwrap_or(u32::MAX);
        let first = weights.first().copied();
        if weights.iter().all(|&weight| Some(weight) == first) {
            return self.part(axis, u32::try_from(index).unwrap_or(u32::MAX), count);
        }
        let length = u64::from(match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        });
        let sum = |parts: &[u32]| {
            parts
                .iter()
                .map(|&w| u64::from(w))
                .fold(0, u64::saturating_add)
        };
        let total = sum(weights).max(1);
        let before = sum(weights.get(..index).unwrap_or_default());
        let through = sum(weights.get(..index.saturating_add(1)).unwrap_or(weights));
        let edge = |weight: u64| {
            let edge = length
                .saturating_mul(weight)
                .checked_div(total)
                .unwrap_or(0);
            u32::try_from(edge).unwrap_or(u32::MAX)
        };
        let start = edge(before);
        self.slice(axis, start, edge(through).saturating_sub(start))
    }

    /// The strip that starts `start` into this one along an axis and is `size` long.
    fn slice(self, axis: Axis, start: u32, size: u32) -> Self {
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

    /// A strip of this height at the top, as far as there is room, and what is left under it.
    pub(crate) fn cut_top(self, height: u32) -> (Self, Self) {
        let height = height.min(self.height);
        let top = Self { height, ..self };
        let rest = Self {
            y: self.y.saturating_add_unsigned(height),
            height: self.height.saturating_sub(height),
            ..self
        };
        (top, rest)
    }

    /// A rectangle of this size, no larger than this one, in its middle.
    pub fn centred(self, width: u32, height: u32) -> Self {
        let width = width.min(self.width);
        let height = height.min(self.height);
        let half = |room: u32, taken: u32| room.saturating_sub(taken).checked_div(2).unwrap_or(0);
        Self {
            x: self.x.saturating_add_unsigned(half(self.width, width)),
            y: self.y.saturating_add_unsigned(half(self.height, height)),
            width,
            height,
        }
    }

    /// Moved `by` pixels in a direction.
    pub(crate) fn stepped(self, direction: Direction, by: i32) -> Self {
        let by = if direction.is_backwards() {
            by.saturating_neg()
        } else {
            by
        };
        match direction.axis() {
            Axis::Horizontal => Self {
                x: self.x.saturating_add(by),
                ..self
            },
            Axis::Vertical => Self {
                y: self.y.saturating_add(by),
                ..self
            },
        }
    }

    /// Moved so that part of its top strip, `bar` high, is on the screen.
    pub(crate) fn kept_within(self, screen: Self, bar: u32) -> Self {
        let left = screen
            .x
            .saturating_add_unsigned(REACHABLE)
            .saturating_sub_unsigned(self.width);
        let right = screen
            .x
            .saturating_add_unsigned(screen.width.saturating_sub(REACHABLE));
        let bottom = screen
            .y
            .saturating_add_unsigned(screen.height.saturating_sub(bar));
        Self {
            x: self.x.min(right).max(left),
            y: self.y.min(bottom).max(screen.y),
            ..self
        }
    }
}

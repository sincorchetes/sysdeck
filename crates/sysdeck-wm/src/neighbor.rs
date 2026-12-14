//! Which screen is next to another, as the arrows of the keyboard see them.

use sysdeck_wm_tree::{Direction, OutputId, Rect};

/// The sides of an area, in a type that does not overflow.
struct Sides {
    left: i64,
    right: i64,
    top: i64,
    bottom: i64,
}

impl Sides {
    fn of(area: &Rect) -> Self {
        let start = |at: i32| i64::from(at);
        Self {
            left: start(area.x),
            right: start(area.x).saturating_add(i64::from(area.width)),
            top: start(area.y),
            bottom: start(area.y).saturating_add(i64::from(area.height)),
        }
    }

    /// The span along the side that does not move with the arrow, and where its middle is.
    fn across(&self, direction: Direction) -> (i64, i64, i64) {
        let (start, end) = match direction {
            Direction::Left | Direction::Right => (self.top, self.bottom),
            Direction::Up | Direction::Down => (self.left, self.right),
        };
        (start, end, start.saturating_add(end) / 2)
    }
}

/// The screen an arrow goes to from one: the nearest that lies wholly beyond its edge, and of
/// those the one that faces it, if any does, before the one that only lies that way.
pub fn neighbor(
    screens: &[(OutputId, Rect)],
    from: OutputId,
    direction: Direction,
) -> Option<OutputId> {
    let here = Sides::of(&screens.iter().find(|(id, _)| *id == from)?.1);
    let (start, end, middle) = here.across(direction);
    screens
        .iter()
        .filter(|(id, _)| *id != from)
        .filter_map(|(id, area)| {
            let there = Sides::of(area);
            let gap = match direction {
                Direction::Right => there.left.saturating_sub(here.right),
                Direction::Left => here.left.saturating_sub(there.right),
                Direction::Down => there.top.saturating_sub(here.bottom),
                Direction::Up => here.top.saturating_sub(there.bottom),
            };
            let (first, last, center) = there.across(direction);
            let faces = first < end && start < last;
            let off = center.saturating_sub(middle).abs();
            (gap >= 0).then_some((!faces, gap, off, *id))
        })
        .min_by_key(|(not_facing, gap, off, _)| (*not_facing, *gap, *off))
        .map(|(_, _, _, id)| id)
}

#[cfg(test)]
mod tests;

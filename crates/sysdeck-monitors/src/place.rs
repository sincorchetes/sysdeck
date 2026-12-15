//! Where each monitor goes. Positions are not saved, only on which side of the others each one
//! is, so what was chosen still makes sense with another TV or without one.

use crate::Side;

/// Where a monitor ends up, from the corner of the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub x: i32,
    pub y: i32,
}

/// The monitor of the computer itself, by the name of its connector.
pub fn is_built_in(name: &str) -> bool {
    ["eDP-", "LVDS-", "DSI-"]
        .iter()
        .any(|kind| name.starts_with(kind))
}

/// Where a mirror is kept: far to the left of everything, so that the pointer and the windows
/// never reach it. It shows what its monitor shows, drawn by the compositor.
pub const MIRROR_AT: i32 = -100_000;

/// The monitor the others are placed by: the first with no side chosen, else the first that is
/// not a mirror, else the first.
fn anchor_of(monitors: &[(u32, u32, Option<Side>)]) -> usize {
    let at = |wanted: &dyn Fn(Option<Side>) -> bool| {
        monitors.iter().position(|(_, _, side)| wanted(*side))
    };
    at(&|side| side.is_none())
        .or_else(|| at(&|side| side != Some(Side::Same)))
        .unwrap_or(0)
}

/// Places monitors of these sizes and sides, in this order. The first with no side chosen stays
/// at the corner; each of the others goes beside all those placed, to the right unless told. A
/// mirror takes no room: it is kept at [`MIRROR_AT`].
pub fn place(monitors: &[(u32, u32, Option<Side>)]) -> Vec<Placed> {
    let anchor = anchor_of(monitors);
    let mut placed = vec![Placed { x: 0, y: 0 }; monitors.len()];
    let Some(&(width, height, _)) = monitors.get(anchor) else {
        return placed;
    };
    let length = |side: u32| i32::try_from(side).unwrap_or(i32::MAX);
    // What is taken so far.
    let (mut left, mut top) = (0_i32, 0_i32);
    let (mut right, mut bottom) = (length(width), length(height));
    let others = monitors.iter().zip(&mut placed).enumerate();
    for (_, (&(width, height, side), at)) in others.filter(|(index, _)| *index != anchor) {
        let (width, height) = (length(width), length(height));
        let (x, y) = match side.unwrap_or(Side::Right) {
            Side::Same => {
                *at = Placed { x: MIRROR_AT, y: 0 };
                continue;
            }
            Side::Right => (right, 0),
            Side::Left => (left.saturating_sub(width), 0),
            Side::Above => (0, top.saturating_sub(height)),
            Side::Below => (0, bottom),
        };
        *at = Placed { x, y };
        left = left.min(x);
        top = top.min(y);
        right = right.max(x.saturating_add(width));
        bottom = bottom.max(y.saturating_add(height));
    }
    placed
}

/// For each monitor, the one it mirrors: the one the others are placed by, for a monitor told
/// to be the same as it.
pub fn mirrors(monitors: &[(u32, u32, Option<Side>)]) -> Vec<Option<usize>> {
    let anchor = anchor_of(monitors);
    monitors
        .iter()
        .enumerate()
        .map(|(at, (_, _, side))| (at != anchor && *side == Some(Side::Same)).then_some(anchor))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(monitors: &[(u32, u32, Option<Side>)]) -> Vec<(i32, i32)> {
        place(monitors).iter().map(|p| (p.x, p.y)).collect()
    }

    const LAPTOP: (u32, u32, Option<Side>) = (100, 50, None);

    #[test]
    fn a_tv_goes_where_it_was_told_and_to_the_right_if_not() {
        let tv = |side| (200, 120, side);
        assert_eq!(at(&[LAPTOP, tv(None)]), [(0, 0), (100, 0)]);
        assert_eq!(at(&[LAPTOP, tv(Some(Side::Right))]), [(0, 0), (100, 0)]);
        assert_eq!(at(&[LAPTOP, tv(Some(Side::Left))]), [(0, 0), (-200, 0)]);
        assert_eq!(at(&[LAPTOP, tv(Some(Side::Above))]), [(0, 0), (0, -120)]);
        assert_eq!(at(&[LAPTOP, tv(Some(Side::Below))]), [(0, 0), (0, 50)]);
    }

    #[test]
    fn a_mirror_takes_no_room_whatever_its_size() {
        let same = |width, height| (width, height, Some(Side::Same));
        let kept = (MIRROR_AT, 0);
        assert_eq!(at(&[LAPTOP, same(100, 50)]), [(0, 0), kept]);
        assert_eq!(at(&[LAPTOP, same(200, 120)]), [(0, 0), kept]);
        // The next one still goes beside what is there, not beside the mirror.
        let tv = (200, 120, None);
        assert_eq!(at(&[LAPTOP, same(100, 50), tv]), [(0, 0), kept, (100, 0)]);
    }

    #[test]
    fn a_monitor_told_to_be_the_same_mirrors_the_one_the_others_are_placed_by() {
        let same = |width, height| (width, height, Some(Side::Same));
        let tv = (200, 120, None);
        let screens = [LAPTOP, same(100, 50), tv, same(30, 30)];
        assert_eq!(mirrors(&screens), [None, Some(0), None, Some(0)]);
        // With no one placed freely, it is the first that is not a mirror.
        let both = [same(1, 1), (5, 5, Some(Side::Left)), same(2, 2)];
        assert_eq!(mirrors(&both), [Some(1), None, Some(1)]);
        assert_eq!(mirrors(&[]), Vec::<Option<usize>>::new());
    }

    #[test]
    fn a_mirror_is_kept_to_the_left_of_every_screen_even_one_put_to_the_left() {
        let far_left = (1920, 1080, Some(Side::Left));
        let found = at(&[LAPTOP, far_left, (50, 50, Some(Side::Same))]);
        assert!(found[2].0 < found[1].0, "{found:?}");
        assert!(found[2].0 < found[0].0, "{found:?}");
    }

    #[test]
    fn the_laptop_can_be_told_a_side_too() {
        let laptop = (100, 50, Some(Side::Right));
        assert_eq!(at(&[laptop, (200, 120, None)]), [(200, 0), (0, 0)]);
        // With a side for every one, the first stays.
        let tv = (200, 120, Some(Side::Left));
        assert_eq!(at(&[laptop, tv]), [(0, 0), (-200, 0)]);
    }

    #[test]
    fn each_goes_beside_all_the_ones_before() {
        let (tv, other) = ((200, 120, None), (10, 10, Some(Side::Left)));
        let left = (30, 30, Some(Side::Left));
        assert_eq!(
            at(&[LAPTOP, tv, other, left, tv]),
            [(0, 0), (100, 0), (-10, 0), (-40, 0), (300, 0)]
        );
        let above = |height| (10, height, Some(Side::Above));
        assert_eq!(
            at(&[LAPTOP, above(20), above(5)]),
            [(0, 0), (0, -20), (0, -25)]
        );
        let below = (10, 20, Some(Side::Below));
        assert_eq!(at(&[LAPTOP, below, below]), [(0, 0), (0, 50), (0, 70)]);
        assert_eq!(at(&[]), []);
    }

    #[test]
    fn the_screen_of_a_laptop_is_built_in_and_a_tv_is_not() {
        assert!(["eDP-1", "LVDS-1", "DSI-1"].into_iter().all(is_built_in));
        assert!(
            !["HDMI-A-1", "DP-1", "Virtual-1"]
                .into_iter()
                .any(is_built_in)
        );
    }
}

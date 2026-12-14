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

/// Places monitors of these sizes and sides, in this order. The first with no side chosen stays
/// at the corner; each of the others goes beside all those placed, to the right unless told.
pub fn place(monitors: &[(u32, u32, Option<Side>)]) -> Vec<Placed> {
    let anchor = monitors
        .iter()
        .position(|(_, _, side)| side.is_none())
        .unwrap_or(0);
    let mut placed = vec![Placed { x: 0, y: 0 }; monitors.len()];
    let Some(&(width, height, _)) = monitors.get(anchor) else {
        return placed;
    };
    let length = |side: u32| i32::try_from(side).unwrap_or(i32::MAX);
    // What is taken so far.
    let (mut left, mut top) = (0_i32, 0_i32);
    let (mut right, mut bottom) = (length(width), length(height));
    let sizes: Vec<(i32, i32)> = monitors
        .iter()
        .map(|&(width, height, _)| (length(width), length(height)))
        .collect();
    let others = monitors.iter().zip(&mut placed).enumerate();
    for (_, (&(width, height, side), at)) in others.filter(|(index, _)| *index != anchor) {
        let (width, height) = (length(width), length(height));
        let same_size = Some((width, height)) == sizes.get(anchor).copied();
        let (x, y) = match side.unwrap_or(Side::Right) {
            Side::Same if same_size => (0, 0),
            Side::Right | Side::Same => (right, 0),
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

/// For each monitor, the one it mirrors: one told to be the same that [`place`] put on top of
/// another that is not a mirror itself.
pub fn mirrors(monitors: &[(u32, u32, Option<Side>)], placed: &[Placed]) -> Vec<Option<usize>> {
    let is_mirror = |at: usize| monitors.get(at).is_some_and(|m| m.2 == Some(Side::Same));
    (0..monitors.len())
        .map(|at| {
            let here = placed.get(at)?;
            let covered = |other: &usize| !is_mirror(*other) && placed.get(*other) == Some(here);
            is_mirror(at)
                .then(|| (0..monitors.len()).find(covered))
                .flatten()
        })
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
    fn a_mirror_covers_the_first_if_it_is_as_large_and_goes_beside_it_if_not() {
        let same = |width, height| (width, height, Some(Side::Same));
        assert_eq!(at(&[LAPTOP, same(100, 50)]), [(0, 0), (0, 0)]);
        assert_eq!(at(&[LAPTOP, same(200, 120)]), [(0, 0), (100, 0)]);
        // The next one still goes beside what is there, not beside the mirror.
        let tv = (200, 120, None);
        assert_eq!(at(&[LAPTOP, same(100, 50), tv]), [(0, 0), (0, 0), (100, 0)]);
    }

    #[test]
    fn only_a_monitor_on_top_of_another_is_a_mirror() {
        let same = |width, height| (width, height, Some(Side::Same));
        let tv = (200, 120, None);
        let screens = [LAPTOP, same(100, 50), tv, same(30, 30)];
        let at = place(&screens);
        assert_eq!(mirrors(&screens, &at), [None, Some(0), None, None]);
        assert_eq!(mirrors(&[], &[]), Vec::<Option<usize>>::new());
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

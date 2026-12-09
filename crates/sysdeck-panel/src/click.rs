//! What on the screen can be clicked.
//!
//! A widget that draws something the user could press says so while it draws: the area, and
//! the keys that pressing it stands for (a hint of a help line, a row of a form, a button).
//! The shell reads them after the frame and, on a click, sends those keys to whoever has the
//! focus as if they had been typed, so a form needs no mouse code of its own and a panel
//! does not know it was clicked.
//!
//! The list lives in the thread that draws (there is one) and is emptied for every frame.

use std::cell::RefCell;

use crossterm::event::KeyCode;
use ratatui::layout::Rect;

/// The most regions kept in one frame, so a widget that draws a lot cannot grow it.
const MAX: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub area: Rect,
    /// What a click on it stands for, in order.
    pub keys: Vec<KeyCode>,
}

impl Region {
    pub fn contains(&self, column: u16, row: u16) -> bool {
        column >= self.area.x
            && column < self.area.right()
            && row >= self.area.y
            && row < self.area.bottom()
    }
}

thread_local! {
    static REGIONS: RefCell<Vec<Region>> = const { RefCell::new(Vec::new()) };
}

/// Says that `area` can be clicked and stands for `keys`. What is drawn later is on top.
pub fn add(area: Rect, keys: impl Into<Vec<KeyCode>>) {
    REGIONS.with_borrow_mut(|regions| {
        if regions.len() < MAX && area.width > 0 && area.height > 0 {
            regions.push(Region {
                area,
                keys: keys.into(),
            });
        }
    });
}

/// The inside of a box with a border, where its lines are.
pub fn inside(rect: Rect) -> Rect {
    Rect {
        x: rect.x + 1,
        y: rect.y + 1,
        width: rect.width.saturating_sub(2),
        height: rect.height.saturating_sub(2),
    }
}

/// The keys that take the cursor of a form from row `from` to row `to`.
pub fn moves(from: usize, to: usize) -> Vec<KeyCode> {
    if to >= from {
        vec![KeyCode::Down; to - from]
    } else {
        vec![KeyCode::Up; from - to]
    }
}

/// Says that each of `count` rows, one line each and the first on line `first` (counted from the
/// top of `inside`), can be clicked: it puts the cursor there and, if `flips` says the row is a
/// switch or a choice, also changes it. The row under the cursor has nothing to say unless
/// it flips.
pub fn rows(inside: Rect, first: usize, count: usize, focus: usize, flips: impl Fn(usize) -> bool) {
    for at in 0..count {
        let Ok(line) = u16::try_from(first + at) else {
            return;
        };
        if line >= inside.height {
            return;
        }
        let mut keys = moves(focus, at);
        if flips(at) {
            keys.push(KeyCode::Right);
        }
        if !keys.is_empty() {
            add(
                Rect {
                    y: inside.y + line,
                    height: 1,
                    ..inside
                },
                keys,
            );
        }
    }
}

/// Forgets what was said, at the start of a frame.
pub fn clear() {
    REGIONS.with_borrow_mut(Vec::clear);
}

/// What was said since the last [`clear`] or `take`, oldest first.
pub fn take() -> Vec<Region> {
    REGIONS.with_borrow_mut(std::mem::take)
}

/// The topmost region at a place, among those given oldest first.
pub fn topmost(regions: &[Region], column: u16, row: u16) -> Option<&Region> {
    regions.iter().rev().find(|r| r.contains(column, row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_added_is_taken_once_in_order() {
        clear();
        add(Rect::new(0, 0, 3, 1), [KeyCode::Enter]);
        add(Rect::new(5, 0, 3, 1), [KeyCode::Down, KeyCode::Right]);

        let taken = take();

        assert_eq!(taken.len(), 2);
        assert_eq!(taken[1].keys, [KeyCode::Down, KeyCode::Right]);
        assert!(take().is_empty());
    }

    #[test]
    fn clearing_forgets_it() {
        add(Rect::new(0, 0, 3, 1), [KeyCode::Enter]);

        clear();

        assert!(take().is_empty());
    }

    #[test]
    fn an_empty_area_is_not_kept() {
        clear();
        add(Rect::new(0, 0, 0, 1), [KeyCode::Enter]);
        add(Rect::new(0, 0, 3, 0), [KeyCode::Enter]);

        assert!(take().is_empty());
    }

    #[test]
    fn a_frame_cannot_keep_more_than_the_limit() {
        clear();
        for _ in 0..MAX + 10 {
            add(Rect::new(0, 0, 1, 1), [KeyCode::Enter]);
        }

        assert_eq!(take().len(), MAX);
    }

    #[test]
    fn the_keys_to_a_row_go_down_or_up_by_the_distance() {
        assert_eq!(moves(1, 3), [KeyCode::Down, KeyCode::Down]);
        assert_eq!(moves(3, 1), [KeyCode::Up, KeyCode::Up]);
        assert!(moves(2, 2).is_empty());
    }

    #[test]
    fn each_row_says_how_to_reach_it_and_the_ones_that_flip_say_to_change_it() {
        clear();

        rows(Rect::new(10, 5, 20, 4), 1, 4, 0, |at| at != 2);
        let regions = take();

        let found: Vec<(u16, Vec<KeyCode>)> =
            regions.iter().map(|r| (r.area.y, r.keys.clone())).collect();
        assert_eq!(
            found,
            [
                (6, vec![KeyCode::Right]),
                (7, vec![KeyCode::Down, KeyCode::Right]),
                (8, vec![KeyCode::Down, KeyCode::Down]),
            ],
            "the fourth row would be past the box"
        );
    }

    #[test]
    fn a_row_under_the_cursor_that_does_not_flip_says_nothing() {
        clear();

        rows(Rect::new(0, 0, 20, 10), 0, 2, 0, |_| false);

        assert_eq!(take().len(), 1);
    }

    #[test]
    fn a_region_has_its_edges() {
        let region = Region {
            area: Rect::new(2, 3, 4, 1),
            keys: vec![],
        };

        assert!(region.contains(2, 3));
        assert!(region.contains(5, 3));
        assert!(!region.contains(6, 3));
        assert!(!region.contains(2, 4));
        assert!(!region.contains(1, 3));
    }

    #[test]
    fn the_one_drawn_last_is_the_one_found() {
        let under = Region {
            area: Rect::new(0, 0, 10, 10),
            keys: vec![KeyCode::Char('a')],
        };
        let over = Region {
            area: Rect::new(2, 2, 3, 1),
            keys: vec![KeyCode::Char('b')],
        };
        let regions = [under, over];

        assert_eq!(topmost(&regions, 3, 2).unwrap().keys, [KeyCode::Char('b')]);
        assert_eq!(topmost(&regions, 8, 8).unwrap().keys, [KeyCode::Char('a')]);
        assert!(topmost(&regions, 20, 20).is_none());
    }
}

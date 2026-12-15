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

/// Says that the rows of a list, one line each, can be clicked: `area` is where the list was
/// drawn, `offset` how many rows are scrolled out above, `count` how many rows there are and
/// `cursor` the one that is chosen. A click on another row moves the cursor to it; a click on the
/// chosen one presses `Enter`, which in a list is what opens or does the main thing with it.
pub fn list(area: Rect, offset: usize, count: usize, cursor: usize) {
    let lines: Vec<usize> = (0..count).collect();
    lines_of_rows(area, offset, &lines, cursor);
}

/// The same for a list that has other lines between its rows (headings, gaps): `lines[row]` is
/// the line of the list that row is on, and `cursor` is a row, not a line.
pub fn lines_of_rows(area: Rect, offset: usize, lines: &[usize], cursor: usize) {
    for (row, line) in lines.iter().enumerate() {
        let Some(shown) = line.checked_sub(offset) else {
            continue;
        };
        let Ok(y) = u16::try_from(shown) else {
            break;
        };
        if y >= area.height {
            continue;
        }
        let keys = if row == cursor {
            vec![KeyCode::Enter]
        } else {
            moves(cursor, row)
        };
        add(
            Rect {
                y: area.y + y,
                height: 1,
                ..area
            },
            keys,
        );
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
mod tests;

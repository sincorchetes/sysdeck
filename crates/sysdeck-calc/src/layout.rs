//! Where the display and the keys go in an area of a given size, and which key a place of the area
//! is. One function decides it, so that what is drawn and what is clicked are the same places. The
//! keypad is the basic block, and in the scientific view also the scientific one, beside it if the
//! area is wide enough and over it if it is tall enough. Nothing here draws or reads a mouse; the
//! places are counted from the corner of the area, in cells of the terminal.
use crate::keypad::{Arrangement, COLUMNS, ROWS, SCIENCE_ROWS};
use crate::state::View;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod science_tests;

/// The width of a key, in cells, is the one that fills the area within these limits.
const MIN_KEY_WIDTH: u16 = 6;
const MAX_KEY_WIDTH: u16 = 9;
/// The lines of the display: the previous line, the expression, the answer and one to breathe.
const DISPLAY_LINES: u16 = 4;
/// Which of them is the answer, counting from the first (what a click on it copies).
const ANSWER_LINE: u16 = 2;
/// Which of them is the last one, where the view is told and a click changes it.
pub const VIEW_LINE: u16 = 3;

/// The narrowest area that has a keypad: every key at its least width.
pub const MIN_WIDTH: u16 = MIN_KEY_WIDTH * COLUMNS as u16;
/// The narrowest area that has the two blocks side by side.
pub const MIN_WIDTH_WIDE: u16 = MIN_WIDTH * 2;
/// The least height with a keypad, the keys one line under the other.
pub const MIN_HEIGHT: u16 = DISPLAY_LINES + ROWS as u16;
/// The least height with the two blocks one over the other.
pub const MIN_HEIGHT_STACKED: u16 = MIN_HEIGHT + SCIENCE_ROWS as u16;

/// The least height with a free line between `rows` rows of keys.
const fn roomy_height(rows: u16) -> u16 {
    DISPLAY_LINES + rows.saturating_mul(2).saturating_sub(1)
}

/// The same for the basic keypad, and for the two blocks one over the other.
#[cfg(test)]
pub const ROOMY_HEIGHT: u16 = roomy_height(ROWS as u16);
#[cfg(test)]
pub const ROOMY_HEIGHT_STACKED: u16 = roomy_height(ROWS as u16 + SCIENCE_ROWS as u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Area {
    /// Whether the place `x`, `y` is in it. The ends of the number line are not special.
    pub fn contains(&self, x: u16, y: u16) -> bool {
        x >= self.x
            && y >= self.y
            && x.saturating_sub(self.x) < self.width
            && y.saturating_sub(self.y) < self.height
    }
}

/// How much of the keypad fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Too small for keys: the display has all the area and the line is typed.
    Text,
    /// The rows of keys one under the other.
    Compact,
    /// A free line between the rows of keys.
    Roomy,
}

/// What a place of the area is, if it is something to click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// A key, by its index (see [`KEYS`](crate::keypad::KEYS)).
    Key(usize),
    /// The line of the answer.
    Answer,
    /// The last line of the display, where the view is told: it changes it.
    View,
}

/// A key and the place it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub key: usize,
    pub area: Area,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub tier: Tier,
    /// Which blocks of keys there are and where. `Basic` too when there are no keys.
    pub arrangement: Arrangement,
    pub display: Area,
    pub keys: Vec<Placed>,
}

/// Which blocks the area has room for, for the view that is wanted. The scientific one, if it fits
/// beside the basic one or over it, and if it does not, the basic one alone.
fn arrangement_for(width: u16, height: u16, view: View) -> Arrangement {
    match view {
        View::Basic => Arrangement::Basic,
        View::Scientific if width >= MIN_WIDTH_WIDE => Arrangement::Wide,
        View::Scientific if height >= MIN_HEIGHT_STACKED => Arrangement::Stacked,
        View::Scientific => Arrangement::Basic,
    }
}

/// The layout of an area of `width` by `height` cells, for the view that is wanted.
pub fn layout(width: u16, height: u16, view: View) -> Layout {
    if width < MIN_WIDTH || height < MIN_HEIGHT {
        let display = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        return Layout {
            tier: Tier::Text,
            arrangement: Arrangement::Basic,
            display,
            keys: Vec::new(),
        };
    }
    let arrangement = arrangement_for(width, height, view);
    let rows = u16::from(arrangement.rows());
    let (tier, lines_per_row) = if height >= roomy_height(rows) {
        (Tier::Roomy, 2)
    } else {
        (Tier::Compact, 1)
    };
    let columns = u16::from(arrangement.columns());
    let key_width = (width / columns).clamp(MIN_KEY_WIDTH, MAX_KEY_WIDTH);
    // The keypad is centered: what is left over is on both sides.
    let left = width.saturating_sub(key_width.saturating_mul(columns)) / 2;
    let keys = (0..arrangement.keys())
        .filter_map(|key| {
            let cell = arrangement.cell(key)?;
            Some(Placed {
                key,
                area: Area {
                    x: left.saturating_add(u16::from(cell.col).saturating_mul(key_width)),
                    y: DISPLAY_LINES
                        .saturating_add(u16::from(cell.row).saturating_mul(lines_per_row)),
                    width: u16::from(cell.span).saturating_mul(key_width),
                    height: 1,
                },
            })
        })
        .collect();
    Layout {
        tier,
        arrangement,
        display: Area {
            x: 0,
            y: 0,
            width,
            height: DISPLAY_LINES,
        },
        keys,
    }
}

impl Layout {
    /// What the place `x`, `y` of the area is: a key, the answer or the line of the view. Without
    /// keys (`Tier::Text`) nothing is, as the text has nothing to click.
    pub fn hit(&self, x: u16, y: u16) -> Option<Hit> {
        if self.tier == Tier::Text {
            return None;
        }
        if let Some(key) = self.key_at(x, y) {
            return Some(Hit::Key(key));
        }
        let line = |at: u16| Area {
            y: self.display.y.saturating_add(at),
            height: 1,
            ..self.display
        };
        if line(ANSWER_LINE).contains(x, y) {
            Some(Hit::Answer)
        } else if line(VIEW_LINE).contains(x, y) {
            Some(Hit::View)
        } else {
            None
        }
    }

    /// The key at the place `x`, `y` of the area, if there is one: the display, the free lines
    /// between the rows and what is outside are none.
    pub fn key_at(&self, x: u16, y: u16) -> Option<usize> {
        self.keys
            .iter()
            .find(|placed| placed.area.contains(x, y))
            .map(|placed| placed.key)
    }
}

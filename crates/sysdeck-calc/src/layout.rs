//! Where the display and the keys of the basic view go in an area of a given size, and which key a
//! place of the area is. One function decides it, so that what is drawn and what is clicked are the
//! same places. Nothing here draws or reads a mouse; the places are counted from the corner of the
//! area, in cells of the terminal.
use crate::keypad::{BASIC, COLUMNS, ROWS};

#[cfg(test)]
mod tests;

/// The width of a key, in cells, is the one that fills the area within these limits.
const MIN_KEY_WIDTH: u16 = 6;
const MAX_KEY_WIDTH: u16 = 9;
/// The lines of the display: the previous line, the expression, the answer and one to breathe.
const DISPLAY_LINES: u16 = 4;
/// Which of them is the answer, counting from the first (what a click on it copies).
const ANSWER_LINE: u16 = 2;

/// The narrowest area that has a keypad: every key at its least width.
pub const MIN_WIDTH: u16 = MIN_KEY_WIDTH * COLUMNS as u16;
/// The least height with a keypad, the keys one line under the other.
pub const MIN_HEIGHT: u16 = DISPLAY_LINES + ROWS as u16;
/// The least height with a free line between the rows of the keys.
pub const ROOMY_HEIGHT: u16 = DISPLAY_LINES + 2 * ROWS as u16 - 1;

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
    /// A key of [`BASIC`], by its index.
    Key(usize),
    /// The line of the answer.
    Answer,
}

/// A key of [`BASIC`] and the place it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub key: usize,
    pub area: Area,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub tier: Tier,
    pub display: Area,
    pub keys: Vec<Placed>,
}

/// The layout of an area of `width` by `height` cells.
pub fn layout(width: u16, height: u16) -> Layout {
    if width < MIN_WIDTH || height < MIN_HEIGHT {
        let display = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        return Layout {
            tier: Tier::Text,
            display,
            keys: Vec::new(),
        };
    }
    let (tier, lines_per_row) = if height >= ROOMY_HEIGHT {
        (Tier::Roomy, 2)
    } else {
        (Tier::Compact, 1)
    };
    let key_width = (width / u16::from(COLUMNS)).clamp(MIN_KEY_WIDTH, MAX_KEY_WIDTH);
    // The keypad is centered: what is left over is on both sides.
    let left = width.saturating_sub(key_width.saturating_mul(u16::from(COLUMNS))) / 2;
    let keys = BASIC
        .iter()
        .enumerate()
        .map(|(key, button)| Placed {
            key,
            area: Area {
                x: left.saturating_add(u16::from(button.col).saturating_mul(key_width)),
                y: DISPLAY_LINES
                    .saturating_add(u16::from(button.row).saturating_mul(lines_per_row)),
                width: u16::from(button.span).saturating_mul(key_width),
                height: 1,
            },
        })
        .collect();
    Layout {
        tier,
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
    /// What the place `x`, `y` of the area is: a key, or the answer. Without keys (`Tier::Text`)
    /// nothing is, as the text has nothing to click.
    pub fn hit(&self, x: u16, y: u16) -> Option<Hit> {
        if self.tier == Tier::Text {
            return None;
        }
        if let Some(key) = self.key_at(x, y) {
            return Some(Hit::Key(key));
        }
        let answer = Area {
            y: self.display.y.saturating_add(ANSWER_LINE),
            height: 1,
            ..self.display
        };
        answer.contains(x, y).then_some(Hit::Answer)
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

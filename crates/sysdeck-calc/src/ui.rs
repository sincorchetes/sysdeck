//! What the screen keeps of the keypad apart from the calculator: whether the keys or the line has
//! the arrows, which key is selected, and which one was just pressed. Nothing here draws or reads a
//! key event: the panel does, and this is tried alone.

use std::iter::once;

use crate::keypad::select::{Way, step};
use crate::keypad::{BASIC, Press};
use crate::keys::Action;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zone {
    /// What is typed: the arrows walk the history.
    #[default]
    Line,
    /// The keys: the arrows move the selection and `Enter` presses.
    Keypad,
}

#[derive(Debug, Default)]
pub struct Ui {
    zone: Zone,
    selected: usize,
    /// The key that was pressed last, lit until the next key (there is no clock to put it out).
    pressed: Option<usize>,
    /// Whether the last drawing had keys: in an area too small for them the keys have nothing to give.
    shown: bool,
}

impl Ui {
    pub fn zone(&self) -> Zone {
        self.zone
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn pressed(&self) -> Option<usize> {
        self.pressed
    }

    /// The drawing says whether it had keys; without them the line has everything.
    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
        if !shown {
            self.zone = Zone::Line;
        }
    }

    /// Whether the keys are what the arrows and `Enter` are for.
    pub fn on_keypad(&self) -> bool {
        self.shown && self.zone == Zone::Keypad
    }

    /// `Tab`: from the line to the keys and back. With no keys it stays on the line.
    pub fn switch_zone(&mut self) {
        self.zone = if self.shown && self.zone == Zone::Line {
            Zone::Keypad
        } else {
            Zone::Line
        };
    }

    pub fn back_to_line(&mut self) {
        self.zone = Zone::Line;
    }

    pub fn go(&mut self, way: Way) {
        self.selected = step(self.selected, way);
    }

    /// The key that is lit now, if any.
    pub fn light(&mut self, key: Option<usize>) {
        self.pressed = key;
    }
}

/// The key that has the character `c` as its label or as what it types, or the decimal mark.
pub fn key_of_char(c: char) -> Option<usize> {
    BASIC.iter().position(|key| {
        key.label.chars().eq(once(c))
            || match key.press {
                Press::Text(text) => text.trim().chars().eq(once(c)),
                Press::Decimal => c == '.' || c == ',',
                Press::Do(_) => false,
            }
    })
}

/// The key that asks for `action`, if there is one (`Enter` is the `=` key, for one).
pub fn key_of_action(action: Action) -> Option<usize> {
    match action {
        Action::Type(c) => key_of_char(c),
        other => BASIC.iter().position(|key| key.press == Press::Do(other)),
    }
}

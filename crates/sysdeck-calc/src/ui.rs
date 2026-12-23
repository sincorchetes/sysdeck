//! What the screen keeps of the keypad apart from the calculator: whether the keys or the line has
//! the arrows, which key is selected, and which one was just pressed. Nothing here draws or reads a
//! key event: the panel does, and this is tried alone.

use std::iter::once;

use ratatui::layout::{Position, Rect};

use crate::keypad::select::{Way, step};
use crate::keypad::{Arrangement, BASIC, KEYS, Press, key_of};
use crate::keys::Action;
use crate::layout::{Hit, layout};
use crate::state::View;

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
    /// Where the last drawing was on the screen, for the mouse, whose places are the screen's.
    area: Rect,
    /// Which blocks of keys the last drawing had, for the arrows: the grid they move over.
    arrangement: Arrangement,
    /// The view of the last drawing, for the mouse: the layout that a click is looked up in.
    view: View,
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

    pub fn set_area(&mut self, area: Rect) {
        self.area = area;
    }

    pub fn set_view(&mut self, view: View) {
        self.view = view;
    }

    /// The blocks that the drawing had. A selected key that is not one of them (the view went back to
    /// the basic one with a scientific key selected) is replaced by the last of the basic block, `=`.
    pub fn set_arrangement(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement;
        if arrangement.cell(self.selected).is_none() {
            self.selected = BASIC.len().saturating_sub(1);
        }
    }

    /// What a place of the screen is, as the last drawing put it: the layout of that area, whose
    /// places are counted from its corner. Outside the area, and before any drawing, nothing.
    pub fn hit(&self, column: u16, row: u16) -> Option<Hit> {
        if !self.area.contains(Position::new(column, row)) {
            return None;
        }
        let x = column.saturating_sub(self.area.x);
        let y = row.saturating_sub(self.area.y);
        layout(self.area.width, self.area.height, self.view).hit(x, y)
    }

    /// The mouse chose a key: it is the selected one from now on.
    pub fn select(&mut self, key: usize) {
        self.selected = key;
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
        self.selected = step(self.selected, way, self.arrangement);
    }

    /// The key that is lit now, if any.
    pub fn light(&mut self, key: Option<usize>) {
        self.pressed = key;
    }
}

/// The key, of either block, that has the character `c` as its label or as what it types, or the
/// decimal mark. The basic block comes first.
pub fn key_of_char(c: char) -> Option<usize> {
    (0..KEYS).find(|&index| {
        key_of(index).is_some_and(|key| {
            key.label.chars().eq(once(c))
                || match key.press {
                    Press::Text(text) => text.trim().chars().eq(once(c)),
                    Press::Decimal => c == '.' || c == ',',
                    Press::Do(_) => false,
                }
        })
    })
}

/// The key that asks for `action`, if there is one (`Enter` is the `=` key, for one, and `F2` the
/// `Sci` one).
pub fn key_of_action(action: Action) -> Option<usize> {
    match action {
        Action::Type(c) => key_of_char(c),
        other => {
            (0..KEYS).find(|&index| key_of(index).is_some_and(|key| key.press == Press::Do(other)))
        }
    }
}

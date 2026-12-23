//! The keys of the keypad of the basic view, as data: what each one says, what it does and where it
//! is in a grid of five columns and five rows. Nothing here draws, reads a mouse or touches the
//! calculator: the layout puts them on the screen and the panel makes them do what they say.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the panel draws and presses them in the next step"
    )
)]

use crate::keys::Action;

pub mod select;
#[cfg(test)]
mod select_tests;
#[cfg(test)]
mod tests;

/// The columns and the rows of the grid.
pub const COLUMNS: u8 = 5;
pub const ROWS: u8 = 5;

/// What pressing a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Types this text, as the keyboard would.
    Text(&'static str),
    /// Types the decimal mark of the language.
    Decimal,
    /// What a key of the keyboard asks.
    Do(Action),
}

/// What a key is, for the color it is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Digit,
    Operator,
    /// What takes something away.
    Erase,
    Equals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Button {
    /// What is drawn on it. It is a symbol, not a sentence of the interface, so it is not translated.
    pub label: &'static str,
    pub press: Press,
    pub kind: Kind,
    pub col: u8,
    pub row: u8,
    /// How many columns it takes.
    pub span: u8,
}

const fn key(label: &'static str, press: Press, kind: Kind, col: u8, row: u8) -> Button {
    Button {
        label,
        press,
        kind,
        col,
        row,
        span: 1,
    }
}

const fn digit(label: &'static str, col: u8, row: u8) -> Button {
    key(label, Press::Text(label), Kind::Digit, col, row)
}

/// A sign of an operation: what is drawn may be nicer than what is typed (`÷` types `/`).
const fn sign(label: &'static str, typed: &'static str, col: u8, row: u8) -> Button {
    key(label, Press::Text(typed), Kind::Operator, col, row)
}

/// The keys of the basic view, from the top left, row by row.
pub const BASIC: [Button; 24] = [
    key("C", Press::Do(Action::ClearLine), Kind::Erase, 0, 0),
    sign("(", "(", 1, 0),
    sign(")", ")", 2, 0),
    sign("mod", " mod ", 3, 0),
    sign("÷", "/", 4, 0),
    digit("7", 0, 1),
    digit("8", 1, 1),
    digit("9", 2, 1),
    sign("^", "^", 3, 1),
    sign("×", "*", 4, 1),
    digit("4", 0, 2),
    digit("5", 1, 2),
    digit("6", 2, 2),
    sign("!", "!", 3, 2),
    sign("−", "-", 4, 2),
    digit("1", 0, 3),
    digit("2", 1, 3),
    digit("3", 2, 3),
    sign("ans", "ans", 3, 3),
    sign("+", "+", 4, 3),
    digit("0", 0, 4),
    key(".", Press::Decimal, Kind::Digit, 1, 4),
    key("⌫", Press::Do(Action::Backspace), Kind::Erase, 2, 4),
    Button {
        label: "=",
        press: Press::Do(Action::Submit),
        kind: Kind::Equals,
        col: 3,
        row: 4,
        span: 2,
    },
];

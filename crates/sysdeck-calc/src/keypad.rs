//! The keys of the keypad of the basic view, as data: what each one says, what it does and where it
//! is in a grid of five columns and five rows. Nothing here draws, reads a mouse or touches the
//! calculator: the layout puts them on the screen and the panel makes them do what they say.
use crate::keys::Action;

mod press;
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
    /// A function or a constant of the scientific block.
    Function,
    /// What changes the state of the calculator (the angle, the memory, the view).
    Mode,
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

/// The rows of the scientific block (its columns are those of the basic one).
pub const SCIENCE_ROWS: u8 = 4;

const fn function(label: &'static str, typed: &'static str, col: u8, row: u8) -> Button {
    key(label, Press::Text(typed), Kind::Function, col, row)
}

const fn mode(label: &'static str, action: Action, col: u8, row: u8) -> Button {
    key(label, Press::Do(action), Kind::Mode, col, row)
}

/// The keys of the scientific block, from the top left, row by row. Only what the engine has: a
/// function types its name and the parenthesis it opens, and the closing one is typed.
pub const SCIENCE: [Button; 20] = [
    function("sin", "sin(", 0, 0),
    function("cos", "cos(", 1, 0),
    function("tan", "tan(", 2, 0),
    function("asin", "asin(", 3, 0),
    function("acos", "acos(", 4, 0),
    function("atan", "atan(", 0, 1),
    function("ln", "ln(", 1, 1),
    function("log", "log(", 2, 1),
    function("exp", "exp(", 3, 1),
    function("sqrt", "sqrt(", 4, 1),
    function("cbrt", "cbrt(", 0, 2),
    function("abs", "abs(", 1, 2),
    function("π", "pi", 2, 2),
    function("e", "e", 3, 2),
    function("mem", "mem", 4, 2),
    // The unit of the angles is told by its label when it is drawn.
    mode("DEG", Action::CycleAngle, 0, 3),
    mode("M+", Action::MemoryAdd, 1, 3),
    mode("M−", Action::MemorySubtract, 2, 3),
    mode("MC", Action::MemoryClear, 3, 3),
    mode("Sci", Action::ToggleView, 4, 3),
];

/// How many keys there are: those of the basic block, then those of the scientific one. A key is its
/// index in this order, whatever the arrangement.
pub const KEYS: usize = BASIC.len() + SCIENCE.len();

/// The key with this index, from either block.
pub fn key_of(index: usize) -> Option<&'static Button> {
    match BASIC.get(index) {
        Some(button) => Some(button),
        None => SCIENCE.get(index.checked_sub(BASIC.len())?),
    }
}

/// Where the blocks are in relation to each other: the grid that the keys are placed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Arrangement {
    /// Only the basic block.
    #[default]
    Basic,
    /// The scientific block on the left of the basic one, their rows side by side.
    Wide,
    /// The scientific block over the basic one.
    Stacked,
}

/// The cells of the grid that a key takes, counted from the top left of the whole grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub col: u8,
    pub row: u8,
    pub span: u8,
}

impl Arrangement {
    pub const fn columns(self) -> u8 {
        match self {
            Self::Basic | Self::Stacked => COLUMNS,
            Self::Wide => COLUMNS.saturating_mul(2),
        }
    }

    pub const fn rows(self) -> u8 {
        match self {
            Self::Basic | Self::Wide => ROWS,
            Self::Stacked => ROWS.saturating_add(SCIENCE_ROWS),
        }
    }

    /// How many keys there are in it: the indices `0..keys()` are its keys.
    pub const fn keys(self) -> usize {
        match self {
            Self::Basic => BASIC.len(),
            Self::Wide | Self::Stacked => KEYS,
        }
    }

    /// The cells of the key `index` in this arrangement; `None` if it is not one of its keys.
    pub fn cell(self, index: usize) -> Option<Cell> {
        let button = key_of(index)?;
        let science = index >= BASIC.len();
        let (col, row) = match (self, science) {
            (Self::Basic, true) => return None,
            (Self::Wide, false) => (button.col.checked_add(COLUMNS)?, button.row),
            (Self::Stacked, false) => (button.col, button.row.checked_add(SCIENCE_ROWS)?),
            _ => (button.col, button.row),
        };
        Some(Cell {
            col,
            row,
            span: button.span,
        })
    }
}

#[cfg(test)]
mod science_tests;

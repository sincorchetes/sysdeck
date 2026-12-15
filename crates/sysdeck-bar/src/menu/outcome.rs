//! What a key does to an open menu, and what came of it.

/// What a key does to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
}

/// What came of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing that shows changed.
    Same,
    /// The menu has to be drawn again.
    Changed,
    /// The entry with this id was chosen: the app is told and the menu closes.
    Click(i32),
    /// The slider with this id was moved a step down (`-1`) or up (`1`); the menu stays.
    Adjust(i32, i8),
    /// The submenu of the entry with this id is not known: the app is asked for it, and the
    /// answer goes to `Open::fill`.
    Fill(i32),
    Close,
}

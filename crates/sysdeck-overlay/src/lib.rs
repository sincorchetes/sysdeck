//! A box in the middle of the screen of `sysdeck-wm` that takes the keyboard while it is
//! there: what the windows that ask for a password share (`sysdeck-polkit`,
//! `sysdeck-keyring-prompt`). It is there only while the content has something to say, over
//! everything, and nothing here knows what is being asked.

#![forbid(unsafe_code)]

pub mod paint;
mod screen;

pub use paint::{Role, WIDTH};
pub use screen::run;
/// Where what the content is told arrives from, and the sender of it, for a thread to hold.
pub use smithay_client_toolkit::reexports::calloop::channel::{Channel, Sender, channel};

/// What a key means to the box, and the characters it types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Escape,
    Up,
    Down,
    Tab,
}

/// What is shown, and what happens to it.
pub trait Content: 'static {
    /// What the rest of the program tells it, from another thread.
    type Event: 'static;
    /// The name of the surface, for the compositor.
    const NAMESPACE: &'static str;

    /// Something arrived. True if what is shown changed.
    fn event(&mut self, event: Self::Event) -> bool;
    /// A key was pressed. True if what is shown changed.
    fn key(&mut self, key: Key) -> bool;
    /// What to show, from the title down; `None` takes the box off the screen and gives the
    /// keyboard back.
    fn lines(&self) -> Option<Vec<(String, Role)>>;
}

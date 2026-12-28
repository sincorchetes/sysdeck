//! What a person types as a secret (a password, a passphrase, a PIN), from the key that is
//! pressed to the call that uses it: one type that is wiped when it is dropped and that no
//! `Debug` prints.
//!
//! The room for it is made once, at its largest, and nothing longer is taken: a text that grew
//! would be moved, and what it left behind would not be wiped. Control characters are not taken
//! either, so what is typed is always one line.

use zeroize::{Zeroize, Zeroizing};

/// The longest secret that is taken, in bytes.
pub const MOST: usize = 1024;

/// A secret as it is typed. `expose` is the only way to read it.
#[derive(PartialEq, Eq)]
pub struct Typed(Zeroizing<String>);

impl Typed {
    pub fn new() -> Self {
        Self(Zeroizing::new(String::with_capacity(MOST)))
    }

    /// The secret that `text` is, as far as it fits and with no control character: for what is
    /// not typed key by key (a test, a value that another program gave).
    pub fn of(text: &str) -> Self {
        let mut typed = Self::new();
        for c in text.chars() {
            typed.push(c);
        }
        typed
    }

    /// Adds a character. `false` if it was not taken: a control character, or no room left.
    pub fn push(&mut self, c: char) -> bool {
        let fits = self.0.len().saturating_add(c.len_utf8()) <= MOST;
        if fits && !c.is_control() {
            self.0.push(c);
            true
        } else {
            false
        }
    }

    /// Takes the last character away.
    pub fn pop(&mut self) {
        self.0.pop();
    }

    /// Wipes what was typed. The room is kept.
    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    /// What was typed, leaving nothing behind.
    #[must_use]
    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many characters were typed: what a row of marks shows.
    pub fn count(&self) -> usize {
        self.0.chars().count()
    }

    /// The secret itself, for the one call that needs it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// A copy has room of its own and is wiped by itself.
impl Clone for Typed {
    fn clone(&self) -> Self {
        Self::of(self.expose())
    }
}

impl From<&str> for Typed {
    fn from(text: &str) -> Self {
        Self::of(text)
    }
}

impl Default for Typed {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[hidden]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_read_back_and_counted_by_characters() {
        let mut typed = Typed::new();
        assert!(typed.is_empty());
        for c in "señal".chars() {
            assert!(typed.push(c));
        }
        assert_eq!(typed.expose(), "señal");
        assert_eq!(typed.count(), 5);
        typed.pop();
        assert_eq!(typed.expose(), "seña");
        assert!(!typed.is_empty());
        assert_eq!(Typed::of("seña"), typed);
        assert_ne!(Typed::of("sena"), typed);
    }

    #[test]
    fn a_copy_is_the_same_secret_with_room_of_its_own() {
        let typed = Typed::of("hunter2");
        let mut copy = typed.clone();
        assert_eq!(copy, typed);
        assert_eq!(copy.0.capacity(), typed.0.capacity());
        copy.push('!');
        assert_eq!(typed.expose(), "hunter2", "the original is not touched");
        assert_eq!(Typed::from("hunter2"), typed);
        assert!(Typed::default().is_empty());
    }

    #[test]
    fn it_is_in_no_debug() {
        let shown = format!("{:?}", Typed::of("hunter2"));
        assert_eq!(shown, "[hidden]");
    }

    #[test]
    fn a_control_character_is_not_taken_and_what_is_typed_stays_one_line() {
        let mut typed = Typed::of("a\nb\r\tc\u{1b}");
        assert_eq!(typed.expose(), "abc");
        assert!(!typed.push('\n'));
        assert_eq!(typed.expose(), "abc");
    }

    #[test]
    fn nothing_longer_than_the_most_is_taken_and_the_room_never_grows() {
        let mut typed = Typed::new();
        let room = typed.0.capacity();
        for _ in 0..MOST {
            assert!(typed.push('x'));
        }
        assert!(!typed.push('x'), "one byte over");
        assert!(!typed.push('ñ'));
        assert_eq!(typed.expose().len(), MOST);
        assert_eq!(typed.0.capacity(), room);
        // A character of two bytes that would end past the most is not taken in part.
        typed.pop();
        assert!(!typed.push('ñ'));
        assert!(typed.push('y'));
    }

    #[test]
    fn clearing_wipes_it_and_taking_it_leaves_nothing_behind() {
        let mut typed = Typed::of("hunter2");
        let taken = typed.take();
        assert_eq!(taken.expose(), "hunter2");
        assert!(typed.is_empty());
        assert!(typed.push('z'), "it can be typed into again");

        let mut cleared = Typed::of("hunter2");
        let room = cleared.0.capacity();
        cleared.clear();
        assert!(cleared.is_empty());
        assert_eq!(cleared.0.capacity(), room, "the room is kept");
    }
}

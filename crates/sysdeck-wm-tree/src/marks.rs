//! Marks, as in i3: a window that is given a name to come back to it from wherever the focus is.
//! A name is one letter or digit, so it is typed with one key.

use crate::WindowId;

/// The most marks there are: one for each letter and digit.
pub const MAX_MARKS: usize = 62;

#[derive(Debug, Default)]
pub struct Marks(Vec<(char, WindowId)>);

impl Marks {
    /// Whether `key` can name a mark.
    pub fn is_name(key: char) -> bool {
        key.is_ascii_alphanumeric()
    }

    /// The window now has the mark; it is taken from the one that had it. False if `key` is not
    /// a name.
    pub fn set(&mut self, key: char, window: WindowId) -> bool {
        if !Self::is_name(key) {
            return false;
        }
        self.0.retain(|(name, _)| *name != key);
        if self.0.len() < MAX_MARKS {
            self.0.push((key, window));
        }
        true
    }

    pub fn window(&self, key: char) -> Option<WindowId> {
        self.0
            .iter()
            .find_map(|(name, window)| (*name == key).then_some(*window))
    }

    /// The marks a window has, in the order they were given.
    pub fn of(&self, window: WindowId) -> Vec<char> {
        self.0
            .iter()
            .filter_map(|(name, marked)| (*marked == window).then_some(*name))
            .collect()
    }

    /// A window is gone: its marks go with it.
    pub fn forget(&mut self, window: WindowId) {
        self.0.retain(|(_, marked)| *marked != window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_names_one_window_and_moves_when_given_again() {
        let mut marks = Marks::default();
        assert!(marks.set('a', WindowId(1)));
        assert!(marks.set('a', WindowId(2)));
        assert_eq!(marks.window('a'), Some(WindowId(2)));
        assert_eq!(marks.of(WindowId(1)), Vec::<char>::new());
    }

    #[test]
    fn a_window_may_have_several_marks() {
        let mut marks = Marks::default();
        marks.set('a', WindowId(1));
        marks.set('7', WindowId(1));
        assert_eq!(marks.of(WindowId(1)), ['a', '7']);
    }

    #[test]
    fn only_letters_and_digits_name_a_mark() {
        let mut marks = Marks::default();
        assert!(!marks.set(' ', WindowId(1)));
        assert!(!marks.set('ñ', WindowId(1)));
        assert!(!marks.set('\n', WindowId(1)));
        assert_eq!(marks.window(' '), None);
    }

    #[test]
    fn a_window_that_is_gone_takes_its_marks() {
        let mut marks = Marks::default();
        marks.set('a', WindowId(1));
        marks.set('b', WindowId(2));
        marks.forget(WindowId(1));
        assert_eq!(marks.window('a'), None);
        assert_eq!(marks.window('b'), Some(WindowId(2)));
    }

    #[test]
    fn there_are_never_more_marks_than_names() {
        let mut marks = Marks::default();
        for (id, key) in ('a'..='z').chain('A'..='Z').chain('0'..='9').enumerate() {
            marks.set(key, WindowId(id as u64));
        }
        assert_eq!(marks.0.len(), MAX_MARKS);
    }
}

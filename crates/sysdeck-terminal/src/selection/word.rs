//! The word under a cell, for a double click.

use super::{Cell, Selection};
use crate::screen::Screen;

/// Besides letters and digits, what a path, an address or an option is made of, so a
/// double click takes `/etc/hosts` or `--help` whole.
const JOINERS: &str = "_-./~:@%+=";

fn is_word(contents: &str) -> bool {
    contents
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || JOINERS.contains(c))
}

impl Selection {
    /// The word under `at`, which must be on the rows now shown. `None` on a blank.
    pub fn word_at(screen: &Screen, at: Cell) -> Option<Self> {
        let row = u16::try_from(at.line.checked_sub(screen.top_line())?).ok()?;
        let view = screen.view();
        let cols = view.size().1.get();
        let in_word = |col: u16| view.cell(row, col).is_some_and(|c| is_word(c.contents()));
        if !in_word(at.col) {
            return None;
        }
        let mut first = at.col;
        while first > 0 && in_word(first - 1) {
            first -= 1;
        }
        let mut last = at.col;
        while last + 1 < cols && in_word(last + 1) {
            last += 1;
        }
        let mut word = Self::start(Cell { col: first, ..at });
        word.extend(Cell { col: last, ..at });
        Some(word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Size;

    fn word(input: &[u8], line: usize, col: u16) -> Option<String> {
        let mut screen = Screen::new(Size::clamped(3, 30));
        screen.feed(input);
        let selection = Selection::word_at(&screen, Cell { line, col })?;
        selection.text(&mut screen)
    }

    #[test]
    fn a_word_is_taken_from_any_of_its_cells() {
        for col in 6..=10 {
            assert_eq!(word(b"hello world", 0, col).as_deref(), Some("world"));
        }
        assert_eq!(word(b"hello world", 0, 0).as_deref(), Some("hello"));
    }

    #[test]
    fn a_path_and_an_option_are_taken_whole() {
        assert_eq!(word(b"cat /etc/hosts", 0, 6).as_deref(), Some("/etc/hosts"));
        assert_eq!(
            word(b"ls --all-files", 0, 5).as_deref(),
            Some("--all-files")
        );
    }

    #[test]
    fn a_word_ends_at_the_end_of_the_line() {
        let mut screen = Screen::new(Size::clamped(1, 5));
        screen.feed(b"abcde");
        let selection = Selection::word_at(&screen, Cell { line: 0, col: 4 }).unwrap();
        assert_eq!(selection.text(&mut screen).as_deref(), Some("abcde"));
    }

    #[test]
    fn a_blank_or_a_quote_is_no_word() {
        assert_eq!(word(b"a  b", 0, 1), None);
        assert_eq!(word(b"\"hi\"", 0, 0), None);
        assert_eq!(word(b"hi", 0, 20), None);
    }

    #[test]
    fn a_line_that_is_not_shown_has_no_word() {
        assert_eq!(word(b"hi", 5, 0), None);
    }

    #[test]
    fn the_line_of_the_word_is_the_one_asked() {
        assert_eq!(word(b"one\r\ntwo", 1, 1).as_deref(), Some("two"));
    }
}

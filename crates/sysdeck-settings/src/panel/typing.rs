//! A line of text typed in the panel: the path of the picture of the wallpaper.

use crossterm::event::KeyCode;
use sysdeck_core::wallpaper::MAX_IMAGE_PATH;

/// What a key did to the line.
#[derive(Debug, PartialEq, Eq)]
pub enum Typed {
    /// Still being typed.
    Going,
    /// Enter: this is what was typed.
    Done(String),
    /// Esc: leave it as it was.
    Left,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    text: String,
}

impl Typing {
    /// A line that starts with `text`, which is what there is now.
    pub fn starting_with(text: &str) -> Self {
        let mut line = Self {
            text: String::new(),
        };
        for c in text.chars() {
            line.add(c);
        }
        line
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Adds a character if it is not a control one and the line has room: what is typed or
    /// pasted is bounded by the longest path that is accepted.
    fn add(&mut self, c: char) {
        if !c.is_control() && self.text.len() + c.len_utf8() <= MAX_IMAGE_PATH {
            self.text.push(c);
        }
    }

    pub fn press(&mut self, code: KeyCode) -> Typed {
        match code {
            KeyCode::Enter => return Typed::Done(self.text.clone()),
            KeyCode::Esc => return Typed::Left,
            KeyCode::Char(c) => self.add(c),
            KeyCode::Backspace => {
                self.text.pop();
            }
            _ => {}
        }
        Typed::Going
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_in(line: &mut Typing, text: &str) {
        for c in text.chars() {
            assert_eq!(line.press(KeyCode::Char(c)), Typed::Going);
        }
    }

    #[test]
    fn what_is_typed_is_kept_and_enter_hands_it_over() {
        let mut line = Typing::starting_with("/a");
        type_in(&mut line, "/b.png");
        assert_eq!(line.text(), "/a/b.png");
        assert_eq!(line.press(KeyCode::Enter), Typed::Done("/a/b.png".into()));
    }

    #[test]
    fn backspace_takes_a_character_back_and_esc_leaves() {
        let mut line = Typing::starting_with("/ab");
        assert_eq!(line.press(KeyCode::Backspace), Typed::Going);
        assert_eq!(line.text(), "/a");
        for _ in 0..5 {
            line.press(KeyCode::Backspace);
        }
        assert_eq!(line.text(), "");
        assert_eq!(line.press(KeyCode::Esc), Typed::Left);
    }

    #[test]
    fn other_keys_do_nothing() {
        let mut line = Typing::starting_with("/a");
        for key in [KeyCode::Up, KeyCode::Tab, KeyCode::Left, KeyCode::F(1)] {
            assert_eq!(line.press(key), Typed::Going);
        }
        assert_eq!(line.text(), "/a");
    }

    #[test]
    fn a_character_of_control_is_not_kept_and_multibyte_ones_are_counted_in_bytes() {
        let mut line = Typing::starting_with("/a\u{1b}[31m\n");
        assert_eq!(line.text(), "/a[31m");
        type_in(&mut line, "\u{7}\0");
        assert_eq!(line.text(), "/a[31m");
        let mut wide = Typing::starting_with("");
        type_in(&mut wide, "é");
        assert_eq!(wide.text().len(), 2);
    }

    #[test]
    fn the_line_never_has_more_than_the_longest_path() {
        let long = "x".repeat(MAX_IMAGE_PATH + 100);
        let line = Typing::starting_with(&long);
        assert_eq!(line.text().len(), MAX_IMAGE_PATH);
        let mut full = Typing::starting_with(&"x".repeat(MAX_IMAGE_PATH - 1));
        type_in(&mut full, "éy");
        // The two bytes of the first do not fit; the last one does.
        assert_eq!(full.text().len(), MAX_IMAGE_PATH);
        assert!(full.text().ends_with('y'));
    }
}

//! What the program asks of the terminal and the window answers: where the cursor is, the colors,
//! the size. A program that draws with a library (the greeter) may ask before it draws. The window
//! has no clipboard, so a request to copy is dropped.

use sysdeck_grid::{BACKGROUND, FOREGROUND};
use sysdeck_terminal::{Colors, Replies};

/// The answers that are waiting to be written back to the program.
pub struct Answers(Replies);

impl Answers {
    pub fn new() -> Self {
        Self(Replies::with_colors(Colors {
            foreground: FOREGROUND,
            background: BACKGROUND,
        }))
    }

    /// The bytes to write to the program, and none left.
    pub fn take(&mut self) -> Vec<u8> {
        self.0.take()
    }
}

impl vt100::Callbacks for Answers {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        intermediate: Option<u8>,
        second: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        self.0
            .unhandled_csi(screen, intermediate, second, params, c);
    }

    fn unhandled_osc(&mut self, screen: &mut vt100::Screen, params: &[&[u8]]) {
        self.0.unhandled_osc(screen, params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(output: &[u8]) -> (vt100::Parser<Answers>, Vec<u8>) {
        let rows = std::num::NonZeroU16::new(4).unwrap();
        let cols = std::num::NonZeroU16::new(10).unwrap();
        let mut parser = vt100::Parser::new_with_callbacks(rows, cols, 0, Answers::new());
        parser.process(output);
        let answers = parser.callbacks_mut().take();
        (parser, answers)
    }

    #[test]
    fn the_position_of_the_cursor_is_answered() {
        let (_, answers) = parsed(b"ab\x1b[6n");
        assert_eq!(answers, b"\x1b[1;3R");
    }

    #[test]
    fn the_colors_of_the_window_are_answered_to_a_program_that_asks() {
        let (_, answers) = parsed(b"\x1b]11;?\x1b\\");
        let text = String::from_utf8(answers).unwrap();
        // The background of the grid, 1e1e2e, as a terminal says a color.
        assert!(text.contains("1e1e") && text.contains("2e2e"), "{text:?}");
    }

    #[test]
    fn an_answer_is_given_once() {
        let (mut parser, answers) = parsed(b"\x1b[6n");
        assert!(!answers.is_empty());
        assert!(parser.callbacks_mut().take().is_empty());
    }

    #[test]
    fn a_request_to_copy_is_dropped_and_text_asks_nothing() {
        let (_, answers) = parsed(b"\x1b]52;c;aGVsbG8=\x07hello");
        assert!(answers.is_empty());
    }
}

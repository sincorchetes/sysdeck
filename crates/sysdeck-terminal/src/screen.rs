//! The virtual screen the program draws on, with a bounded scrollback.

use std::num::NonZeroU16;

use sysdeck_core::terminal::{DEFAULT_SCROLLBACK, LEAST_SCROLLBACK, MOST_SCROLLBACK};

use crate::{replies::Replies, session::Size};

/// Lines of history kept per terminal when none is chosen. Each line costs about `cols` cells,
/// so the most that can be chosen and [`crate::session::MAX_COLS`] together bound what one
/// terminal can ever hold.
pub const SCROLLBACK_LINES: usize = DEFAULT_SCROLLBACK;

fn cells(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap_or(NonZeroU16::MIN)
}

pub struct Screen {
    parser: vt100::Parser<Replies>,
    size: Size,
}

impl Screen {
    pub fn new(size: Size) -> Self {
        Self::with_scrollback(size, SCROLLBACK_LINES)
    }

    /// With this many lines of history, never fewer or more than what can be chosen.
    pub fn with_scrollback(size: Size, lines: usize) -> Self {
        Self {
            parser: vt100::Parser::new_with_callbacks(
                cells(size.rows),
                cells(size.cols),
                lines.clamp(LEAST_SCROLLBACK, MOST_SCROLLBACK),
                Replies::default(),
            ),
            size,
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// The program's output. Escape sequences that reach outside the screen (window
    /// title, clipboard) are understood and dropped; only questions about the terminal
    /// itself are answered, see [`Self::take_replies`].
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
    }

    /// The answers to the questions the last output asked, to be typed to the program.
    pub fn take_replies(&mut self) -> Vec<u8> {
        self.parser.callbacks_mut().take()
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.parser.set_size(cells(size.rows), cells(size.cols));
            self.size = size;
        }
    }

    pub fn view(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Lines the view is scrolled back from the live screen.
    pub fn offset(&self) -> usize {
        self.view().scrollback()
    }

    pub fn scroll_back(&mut self, lines: usize) {
        let to = self.offset().saturating_add(lines);
        self.parser.screen_mut().set_scrollback(to);
    }

    pub fn scroll_forward(&mut self, lines: usize) {
        let to = self.offset().saturating_sub(lines);
        self.parser.screen_mut().set_scrollback(to);
    }

    /// The line of the history (0 is the oldest kept) on the first row of the view.
    pub fn top_line(&self) -> usize {
        self.view().scrollback_len().saturating_sub(self.offset())
    }

    /// Scrolls so that `line` is on the first row, or as near as the history allows.
    pub fn show_from(&mut self, line: usize) {
        let offset = self.view().scrollback_len().saturating_sub(line);
        self.set_offset(offset);
    }

    pub fn set_offset(&mut self, offset: usize) {
        self.parser.screen_mut().set_scrollback(offset);
    }

    /// Back to the live screen.
    pub fn follow(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(lines: usize) -> Vec<u8> {
        (0..lines)
            .flat_map(|n| format!("line{n}\r\n").into_bytes())
            .collect()
    }

    #[test]
    fn it_shows_what_the_program_printed() {
        let mut screen = Screen::new(Size::clamped(3, 10));
        screen.feed(b"hi");
        assert_eq!(screen.view().contents(), "hi");
    }

    #[test]
    fn scrolling_back_stops_at_the_oldest_line_kept() {
        let mut screen = Screen::new(Size::clamped(5, 10));
        screen.feed(&numbered(20));
        screen.scroll_back(3);
        assert_eq!(screen.offset(), 3);
        screen.scroll_back(10_000);
        assert_eq!(screen.offset(), screen.view().scrollback_len());
        assert!(screen.offset() > 0);
    }

    #[test]
    fn scrolling_forward_and_following_go_back_to_the_live_screen() {
        let mut screen = Screen::new(Size::clamped(5, 10));
        screen.feed(&numbered(20));
        screen.scroll_back(8);
        screen.scroll_forward(3);
        assert_eq!(screen.offset(), 5);
        screen.scroll_forward(100);
        assert_eq!(screen.offset(), 0);
        screen.scroll_back(4);
        screen.follow();
        assert_eq!(screen.offset(), 0);
    }

    #[test]
    fn the_history_never_outgrows_its_limit() {
        let mut screen = Screen::new(Size::clamped(5, 10));
        screen.feed(&numbered(SCROLLBACK_LINES * 3));
        assert_eq!(screen.view().scrollback_len(), SCROLLBACK_LINES);
    }

    #[test]
    fn the_history_is_as_long_as_chosen_within_the_bounds() {
        for (asked, kept) in [
            (300, 300),
            (1, LEAST_SCROLLBACK),
            (u32::MAX as usize, MOST_SCROLLBACK),
        ] {
            let mut screen = Screen::with_scrollback(Size::clamped(5, 10), asked);
            screen.feed(&numbered(MOST_SCROLLBACK + 500));
            assert_eq!(screen.view().scrollback_len(), kept, "{asked}");
        }
    }

    #[test]
    fn resizing_changes_the_size_it_reports() {
        let mut screen = Screen::new(Size::clamped(5, 10));
        screen.resize(Size::clamped(8, 20));
        assert_eq!(screen.size(), Size::clamped(8, 20));
        assert_eq!(screen.view().size().0.get(), 8);
    }

    #[test]
    fn a_question_about_the_cursor_leaves_an_answer_to_take_once() {
        let mut screen = Screen::new(Size::clamped(3, 10));
        screen.feed(b"hi\x1b[6n");
        assert_eq!(screen.take_replies(), b"\x1b[1;3R");
        assert!(screen.take_replies().is_empty());
    }

    #[test]
    fn the_title_and_clipboard_sequences_change_nothing_visible() {
        let mut screen = Screen::new(Size::clamped(3, 20));
        screen.feed(b"\x1b]0;evil title\x07\x1b]52;c;aGVsbG8=\x07ok");
        assert_eq!(screen.view().contents(), "ok");
    }
}

//! The text the user selected with the mouse in one pane.
//!
//! Cells are counted by line from the oldest line of the history, so a selection stays
//! on its text while the history is scrolled, and it can grow past the edge of the pane.
//! The pane drops it when the user types or the window changes size.

use ratatui::{buffer::Buffer, layout::Rect};
use sysdeck_panel::palette;

use crate::{screen::Screen, session::Size};

mod word;

/// A cell of the history and the screen. `line` counts from the oldest line kept. Ordered
/// by line and then by column, which is reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub line: usize,
    pub col: u16,
}

/// From where the mouse went down to where it is now, in either direction. Selecting
/// reads like text: from the first cell to the last, line after line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    anchor: Cell,
    head: Cell,
}

impl Selection {
    /// Nothing is selected until the mouse moves to another cell.
    pub fn start(at: Cell) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    pub fn extend(&mut self, to: Cell) {
        self.head = to;
    }

    fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    fn first_and_last(&self) -> (Cell, Cell) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    fn contains(&self, cell: Cell) -> bool {
        let (first, last) = self.first_and_last();
        !self.is_empty() && first <= cell && cell <= last
    }

    /// The selected text as the program printed it: lines the program wrapped are not
    /// broken, the others end in a newline. `None` when nothing is selected.
    ///
    /// The history is walked one screenful at a time, and left where it was.
    pub fn text(&self, screen: &mut Screen) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let (first, last) = self.first_and_last();
        let shown = screen.offset();
        let text = collect(screen, first, last);
        screen.set_offset(shown);
        (!text.is_empty()).then_some(text)
    }

    /// Marks the selected cells in `buffer`, where the screen of `size` was drawn at
    /// `area` with `top` as the line on its first row.
    pub fn paint(&self, buffer: &mut Buffer, area: Rect, size: Size, top: usize) {
        for row in 0..size.rows.min(area.height) {
            for col in 0..size.cols.min(area.width) {
                if self.contains(Cell {
                    line: top + usize::from(row),
                    col,
                }) {
                    buffer[(area.x + col, area.y + row)]
                        .set_bg(palette::accent())
                        .set_fg(palette::base());
                }
            }
        }
    }
}

/// The text from `first` to `last`, moving the view over the history to reach it.
fn collect(screen: &mut Screen, first: Cell, last: Cell) -> String {
    let rows = usize::from(screen.size().rows);
    let mut text = String::new();
    let mut line = first.line;
    while line <= last.line {
        screen.show_from(line);
        let top = screen.top_line();
        let end = last.line.min(top + rows - 1);
        let Ok(start_row) = u16::try_from(line - top) else {
            break;
        };
        let end_row = u16::try_from(end - top).unwrap_or(start_row);
        let view = screen.view();
        let cols = view.size().1.get();
        let is_last = end == last.line;
        let start_col = if line == first.line { first.col } else { 0 };
        let end_col = if is_last {
            last.col.saturating_add(1).min(cols)
        } else {
            cols
        };
        text.push_str(&view.contents_between(start_row, start_col, end_row, end_col));
        if !is_last && !view.row_wrapped(end_row) {
            text.push('\n');
        }
        line = end + 1;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(line: usize, col: u16) -> Cell {
        Cell { line, col }
    }

    fn selecting(from: Cell, to: Cell) -> Selection {
        let mut selection = Selection::start(from);
        selection.extend(to);
        selection
    }

    fn screen(rows: u16, cols: u16, input: &[u8]) -> Screen {
        let mut screen = Screen::new(Size::clamped(rows, cols));
        screen.feed(input);
        screen
    }

    fn text(selection: Selection, screen: &mut Screen) -> Option<String> {
        selection.text(screen)
    }

    #[test]
    fn a_cell_is_selected_from_the_first_to_the_last_in_reading_order() {
        let s = selecting(cell(1, 3), cell(2, 1));
        for inside in [cell(1, 3), cell(1, 9), cell(2, 0), cell(2, 1)] {
            assert!(s.contains(inside), "{inside:?}");
        }
        for outside in [cell(0, 9), cell(1, 2), cell(2, 2), cell(3, 0)] {
            assert!(!s.contains(outside), "{outside:?}");
        }
    }

    #[test]
    fn it_does_not_matter_which_end_the_mouse_went_down_on() {
        let forward = selecting(cell(0, 1), cell(2, 4));
        let backward = selecting(cell(2, 4), cell(0, 1));
        assert_eq!(forward.first_and_last(), backward.first_and_last());
        assert!(backward.contains(cell(1, 0)));
    }

    #[test]
    fn nothing_is_selected_until_the_mouse_moves_to_another_cell() {
        let mut parser = screen(2, 10, b"hello");
        let click = Selection::start(cell(0, 2));
        assert!(!click.contains(cell(0, 2)));
        assert_eq!(text(click, &mut parser), None);
        let there_and_back = selecting(cell(0, 2), cell(0, 2));
        assert_eq!(text(there_and_back, &mut parser), None);
    }

    #[test]
    fn the_text_of_one_line_includes_both_ends() {
        let mut parser = screen(2, 20, b"hello world");
        assert_eq!(
            text(selecting(cell(0, 0), cell(0, 4)), &mut parser).as_deref(),
            Some("hello")
        );
        assert_eq!(
            text(selecting(cell(0, 10), cell(0, 6)), &mut parser).as_deref(),
            Some("world")
        );
    }

    #[test]
    fn the_text_of_several_lines_ends_each_in_a_newline() {
        let mut parser = screen(3, 10, b"one\r\ntwo\r\nthree");
        let all = selecting(cell(0, 0), cell(2, 4));
        assert_eq!(text(all, &mut parser).as_deref(), Some("one\ntwo\nthree"));
        let part = selecting(cell(0, 1), cell(1, 1));
        assert_eq!(text(part, &mut parser).as_deref(), Some("ne\ntw"));
    }

    #[test]
    fn a_line_the_program_wrapped_is_not_broken() {
        let mut parser = screen(2, 5, b"abcdefgh");
        let all = selecting(cell(0, 0), cell(1, 4));
        assert_eq!(text(all, &mut parser).as_deref(), Some("abcdefgh"));
    }

    #[test]
    fn the_last_column_can_be_selected() {
        let mut parser = screen(1, 5, b"abcde");
        let all = selecting(cell(0, 0), cell(0, 4));
        assert_eq!(text(all, &mut parser).as_deref(), Some("abcde"));
    }

    #[test]
    fn selecting_only_blanks_gives_no_text() {
        let mut parser = screen(2, 10, b"x");
        assert_eq!(text(selecting(cell(1, 0), cell(1, 5)), &mut parser), None);
    }

    #[test]
    fn only_the_selected_cells_are_marked_inside_the_area() {
        let area = Rect::new(2, 1, 6, 3);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 5));
        selecting(cell(0, 1), cell(1, 2)).paint(&mut buffer, area, Size::clamped(3, 6), 0);
        let marked = |x, y| buffer[(x, y)].bg == palette::accent();
        assert!(marked(3, 1) && marked(7, 1) && marked(2, 2) && marked(4, 2));
        assert!(!marked(2, 1), "before the start");
        assert!(!marked(5, 2), "after the end");
        assert!(!marked(2, 3), "a later line");
        assert_eq!(buffer[(3, 1)].fg, palette::base());
    }

    #[test]
    fn a_selection_that_reaches_into_the_history_copies_what_scrolled_away() {
        let mut screen = screen(3, 10, b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
        let top = screen.top_line();
        assert_eq!(top, 2);
        let all = selecting(cell(0, 0), cell(top + 2, 3));
        assert_eq!(
            text(all, &mut screen).as_deref(),
            Some("one\ntwo\nthree\nfour\nfive")
        );
        assert_eq!(screen.top_line(), top, "the view is left where it was");
    }

    #[test]
    fn the_marks_follow_the_text_when_the_view_is_scrolled() {
        let area = Rect::new(0, 0, 4, 2);
        let mut buffer = Buffer::empty(area);
        selecting(cell(5, 0), cell(5, 2)).paint(&mut buffer, area, Size::clamped(2, 4), 4);
        assert_ne!(buffer[(0, 0)].bg, palette::accent());
        assert_eq!(buffer[(0, 1)].bg, palette::accent());
    }

    #[test]
    fn what_is_beyond_the_area_is_not_painted() {
        let area = Rect::new(0, 0, 3, 1);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 3));
        let everything = selecting(cell(0, 0), cell(2, 9));
        everything.paint(&mut buffer, area, Size::clamped(3, 10), 0);
        assert_eq!(buffer[(2, 0)].bg, palette::accent());
        assert_ne!(buffer[(3, 0)].bg, palette::accent());
        assert_ne!(buffer[(0, 1)].bg, palette::accent());
    }
}

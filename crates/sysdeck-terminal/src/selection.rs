//! The text the user selected with the mouse in one pane.
//!
//! Cells are counted from the top left of the pane's screen as it is shown, so a
//! selection stays right only while the screen does not move: the pane drops it when
//! the program prints, the window changes size or the history is scrolled.

use ratatui::{buffer::Buffer, layout::Rect};
use sysdeck_panel::palette;

use crate::session::Size;

/// A cell of the screen. Ordered by row and then by column, which is reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub row: u16,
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
    pub fn text(&self, view: &vt100::Screen) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let (first, last) = self.first_and_last();
        let (_, cols) = view.size();
        let after_last = last.col.saturating_add(1).min(cols.get());
        let text = view.contents_between(first.row, first.col, last.row, after_last);
        (!text.is_empty()).then_some(text)
    }

    /// Marks the selected cells in `buffer`, where the screen of `size` was drawn at
    /// `area`.
    pub fn paint(&self, buffer: &mut Buffer, area: Rect, size: Size) {
        for row in 0..size.rows.min(area.height) {
            for col in 0..size.cols.min(area.width) {
                if self.contains(Cell { row, col }) {
                    buffer[(area.x + col, area.y + row)]
                        .set_bg(palette::accent())
                        .set_fg(palette::base());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use super::*;

    fn cell(row: u16, col: u16) -> Cell {
        Cell { row, col }
    }

    fn selecting(from: Cell, to: Cell) -> Selection {
        let mut selection = Selection::start(from);
        selection.extend(to);
        selection
    }

    fn screen(rows: u16, cols: u16, input: &[u8]) -> vt100::Parser {
        let n = |v| NonZeroU16::new(v).unwrap();
        let mut parser = vt100::Parser::new(n(rows), n(cols), 0);
        parser.process(input);
        parser
    }

    fn text(selection: Selection, parser: &vt100::Parser) -> Option<String> {
        selection.text(parser.screen())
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
        let parser = screen(2, 10, b"hello");
        let click = Selection::start(cell(0, 2));
        assert!(!click.contains(cell(0, 2)));
        assert_eq!(text(click, &parser), None);
        let there_and_back = selecting(cell(0, 2), cell(0, 2));
        assert_eq!(text(there_and_back, &parser), None);
    }

    #[test]
    fn the_text_of_one_line_includes_both_ends() {
        let parser = screen(2, 20, b"hello world");
        assert_eq!(
            text(selecting(cell(0, 0), cell(0, 4)), &parser).as_deref(),
            Some("hello")
        );
        assert_eq!(
            text(selecting(cell(0, 10), cell(0, 6)), &parser).as_deref(),
            Some("world")
        );
    }

    #[test]
    fn the_text_of_several_lines_ends_each_in_a_newline() {
        let parser = screen(3, 10, b"one\r\ntwo\r\nthree");
        let all = selecting(cell(0, 0), cell(2, 4));
        assert_eq!(text(all, &parser).as_deref(), Some("one\ntwo\nthree"));
        let part = selecting(cell(0, 1), cell(1, 1));
        assert_eq!(text(part, &parser).as_deref(), Some("ne\ntw"));
    }

    #[test]
    fn a_line_the_program_wrapped_is_not_broken() {
        let parser = screen(2, 5, b"abcdefgh");
        let all = selecting(cell(0, 0), cell(1, 4));
        assert_eq!(text(all, &parser).as_deref(), Some("abcdefgh"));
    }

    #[test]
    fn the_last_column_can_be_selected() {
        let parser = screen(1, 5, b"abcde");
        let all = selecting(cell(0, 0), cell(0, 4));
        assert_eq!(text(all, &parser).as_deref(), Some("abcde"));
    }

    #[test]
    fn selecting_only_blanks_gives_no_text() {
        let parser = screen(2, 10, b"x");
        assert_eq!(text(selecting(cell(1, 0), cell(1, 5)), &parser), None);
    }

    #[test]
    fn only_the_selected_cells_are_marked_inside_the_area() {
        let area = Rect::new(2, 1, 6, 3);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 5));
        selecting(cell(0, 1), cell(1, 2)).paint(&mut buffer, area, Size::clamped(3, 6));
        let marked = |x, y| buffer[(x, y)].bg == palette::accent();
        assert!(marked(3, 1) && marked(7, 1) && marked(2, 2) && marked(4, 2));
        assert!(!marked(2, 1), "before the start");
        assert!(!marked(5, 2), "after the end");
        assert!(!marked(2, 3), "a later line");
        assert_eq!(buffer[(3, 1)].fg, palette::base());
    }

    #[test]
    fn what_is_beyond_the_area_is_not_painted() {
        let area = Rect::new(0, 0, 3, 1);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 3));
        let everything = selecting(cell(0, 0), cell(2, 9));
        everything.paint(&mut buffer, area, Size::clamped(3, 10));
        assert_eq!(buffer[(2, 0)].bg, palette::accent());
        assert_ne!(buffer[(3, 0)].bg, palette::accent());
        assert_ne!(buffer[(0, 1)].bg, palette::accent());
    }
}

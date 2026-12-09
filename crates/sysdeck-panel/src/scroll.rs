//! Vertical scrolling shared by the panels.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, text::Line, widgets::Paragraph};

/// Lines moved by `PageUp` and `PageDown`.
pub const PAGE: usize = 10;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Scroll {
    offset: usize,
}

impl Scroll {
    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn reset(&mut self) {
        self.offset = 0;
    }

    /// Moves by a scrolling key (arrows, `j`/`k`, page keys). `false` if `code` is not one.
    pub fn handle_key(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.offset += 1,
            KeyCode::Up | KeyCode::Char('k') => self.offset = self.offset.saturating_sub(1),
            KeyCode::PageDown => self.offset += PAGE,
            KeyCode::PageUp => self.offset = self.offset.saturating_sub(PAGE),
            _ => return false,
        }
        true
    }

    /// Keeps the offset inside the content. Only the renderer knows how tall the content
    /// and the viewport are, so it is the one that calls this.
    pub fn clamp(&mut self, max: usize) {
        self.offset = self.offset.min(max);
    }

    /// Moves the offset the least that brings `line` inside a viewport `height` lines
    /// tall, for a panel that keeps a selected line in view.
    pub fn reveal(&mut self, line: usize, height: usize) {
        let lowest_offset = (line + 1).saturating_sub(height);
        self.offset = self.offset.min(line).max(lowest_offset);
    }

    /// Draws `lines` in `area` scrolled by the offset, first clamping it to the content.
    pub fn show(&mut self, frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>) {
        self.clamp(lines.len().saturating_sub(usize::from(area.height)));
        let offset = u16::try_from(self.offset).unwrap_or(u16::MAX);
        frame.render_widget(Paragraph::new(lines).scroll((offset, 0)), area);
    }

    /// Draws a list with one line per row, as [`Scroll::show`] does, and says that its rows can
    /// be clicked: `cursor` is the row that is chosen (see [`crate::click::list`]).
    pub fn show_list(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        lines: Vec<Line<'static>>,
        cursor: usize,
    ) {
        let rows: Vec<usize> = (0..lines.len()).collect();
        self.show_rows(frame, area, lines, &rows, cursor);
    }

    /// The same for a list with other lines between its rows: `row_lines[row]` is the line of
    /// `lines` that row is on, and `cursor` is a row, not a line.
    pub fn show_rows(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        lines: Vec<Line<'static>>,
        row_lines: &[usize],
        cursor: usize,
    ) {
        self.show(frame, area, lines);
        crate::click::lines_of_rows(area, self.offset, row_lines, cursor);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn press(scroll: &mut Scroll, codes: &[KeyCode]) {
        for code in codes {
            scroll.handle_key(*code);
        }
    }

    #[test]
    fn down_keys_scroll_down_and_up_keys_scroll_up() {
        let mut scroll = Scroll::default();
        press(
            &mut scroll,
            &[KeyCode::Down, KeyCode::Char('j'), KeyCode::Down],
        );
        assert_eq!(scroll.offset(), 3);
        press(&mut scroll, &[KeyCode::Up, KeyCode::Char('k')]);
        assert_eq!(scroll.offset(), 1);
    }

    #[test]
    fn scrolling_up_stops_at_the_top() {
        let mut scroll = Scroll::default();
        press(&mut scroll, &[KeyCode::Up, KeyCode::Up]);
        assert_eq!(scroll.offset(), 0);
    }

    #[test]
    fn pages_move_ten_lines_and_stop_at_the_top() {
        let mut scroll = Scroll::default();
        press(&mut scroll, &[KeyCode::PageDown, KeyCode::PageDown]);
        assert_eq!(scroll.offset(), 20);
        scroll.handle_key(KeyCode::PageUp);
        assert_eq!(scroll.offset(), 10);
        press(&mut scroll, &[KeyCode::PageUp, KeyCode::PageUp]);
        assert_eq!(scroll.offset(), 0);
    }

    #[test]
    fn other_keys_are_not_scrolling_keys() {
        let mut scroll = Scroll::default();
        assert!(!scroll.handle_key(KeyCode::Char('x')));
        assert!(!scroll.handle_key(KeyCode::Enter));
        assert_eq!(scroll.offset(), 0);
        for code in [KeyCode::Down, KeyCode::Char('k'), KeyCode::PageUp] {
            assert!(scroll.handle_key(code), "{code:?}");
        }
    }

    #[test]
    fn clamp_never_goes_past_the_limit() {
        let mut scroll = Scroll::default();
        scroll.handle_key(KeyCode::PageDown);
        scroll.clamp(4);
        assert_eq!(scroll.offset(), 4);
        scroll.clamp(100);
        assert_eq!(scroll.offset(), 4);
    }

    #[test]
    fn reveal_leaves_the_offset_while_the_line_is_in_view() {
        let mut scroll = Scroll::default();
        scroll.handle_key(KeyCode::PageDown); // offset 10, viewport lines 10..=14
        for line in [10, 12, 14] {
            scroll.reveal(line, 5);
            assert_eq!(scroll.offset(), 10, "line {line}");
        }
    }

    #[test]
    fn reveal_scrolls_up_to_a_line_above_the_viewport() {
        let mut scroll = Scroll::default();
        scroll.handle_key(KeyCode::PageDown);
        scroll.reveal(9, 5);
        assert_eq!(scroll.offset(), 9);
    }

    #[test]
    fn reveal_scrolls_down_so_a_line_below_the_viewport_is_the_last_one() {
        let mut scroll = Scroll::default();
        scroll.handle_key(KeyCode::PageDown);
        scroll.reveal(15, 5);
        assert_eq!(scroll.offset(), 11);
        scroll.reveal(40, 5);
        assert_eq!(scroll.offset(), 36);
    }

    #[test]
    fn reset_goes_back_to_the_top() {
        let mut scroll = Scroll::default();
        scroll.handle_key(KeyCode::PageDown);
        scroll.reset();
        assert_eq!(scroll.offset(), 0);
    }

    #[test]
    fn a_list_shown_says_which_rows_can_be_clicked_whatever_the_scroll() {
        let lines: Vec<Line<'static>> = (0..10).map(|i| Line::from(format!("row {i}"))).collect();
        let mut scroll = Scroll::default();
        scroll.reveal(6, 4); // the rows 3 to 6 are shown
        let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
        crate::click::clear();
        term.draw(|f| scroll.show_list(f, f.area(), lines, 6))
            .unwrap();

        let regions = crate::click::take();

        // The row 3 is on the first line, and takes the cursor up three rows.
        assert_eq!(regions[0].area.y, 0);
        assert_eq!(regions[0].keys, vec![KeyCode::Up; 3]);
        // The chosen row, the last one shown, presses Enter.
        assert_eq!(regions[3].area.y, 3);
        assert_eq!(regions[3].keys, vec![KeyCode::Enter]);
        assert_eq!(regions.len(), 4);
    }

    #[test]
    fn rows_between_headings_are_clicked_where_they_are_drawn() {
        let lines: Vec<Line<'static>> = ["head", "a", "b", "", "head", "c"]
            .into_iter()
            .map(|t| Line::from(t.to_owned()))
            .collect();
        let mut scroll = Scroll::default();
        let mut term = Terminal::new(TestBackend::new(20, 8)).unwrap();
        crate::click::clear();
        term.draw(|f| scroll.show_rows(f, f.area(), lines, &[1, 2, 5], 0))
            .unwrap();

        let at: Vec<(u16, Vec<KeyCode>)> = crate::click::take()
            .into_iter()
            .map(|r| (r.area.y, r.keys))
            .collect();

        assert_eq!(
            at,
            [
                (1, vec![KeyCode::Enter]),
                (2, vec![KeyCode::Down]),
                (5, vec![KeyCode::Down, KeyCode::Down]),
            ]
        );
    }

    #[test]
    fn show_scrolls_the_lines_and_stops_at_the_last_one() {
        let lines: Vec<Line<'static>> = (0..10).map(|i| Line::from(format!("line {i}"))).collect();
        let mut scroll = Scroll::default();
        for _ in 0..5 {
            scroll.handle_key(KeyCode::PageDown);
        }
        let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
        term.draw(|f| scroll.show(f, f.area(), lines)).unwrap();
        // 10 lines in 4 rows: the last offset is 6.
        assert_eq!(scroll.offset(), 6);
        let out = term.backend().to_string();
        assert!(out.contains("line 9") && !out.contains("line 5"), "{out}");
    }
}

//! The mouse over one pane: reports for a program that asked for it, and sysdeck's own
//! selection.

use crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::{Pane, State};
use crate::{
    link,
    report::{self, Mouse},
    screen::Screen,
    selection::{Cell, Selection},
    session::Size,
};

/// The cell of a screen of `size` drawn at `area` that is under the mouse. What is
/// outside the area counts as the nearest edge, so a drag that leaves the pane keeps
/// going up to its border.
fn visible_cell(area: Rect, size: Size, column: u16, row: u16) -> (u16, u16) {
    (
        row.saturating_sub(area.y).min(size.rows - 1),
        column.saturating_sub(area.x).min(size.cols - 1),
    )
}

/// The same cell, counted from the oldest line of the history.
fn cell_at(area: Rect, screen: &Screen, column: u16, row: u16) -> Cell {
    let (row, col) = visible_cell(area, screen.size(), column, row);
    Cell {
        line: screen.top_line() + usize::from(row),
        col,
    }
}

/// How many lines the history moves for a pointer that is `past` rows beyond the pane's
/// edge: the farther, the faster, up to a screenful.
fn autoscroll_lines(past: u16, rows: u16) -> usize {
    usize::from(past.max(1).min(rows.max(1)))
}

impl Pane {
    /// Tells the program about the mouse, if it asked for this and the pane shows its
    /// live screen (in the history the cells are not the program's). Says whether it did.
    pub fn report_mouse(&mut self, mouse: MouseEvent) -> bool {
        let State::Live(live) = &self.state else {
            return false;
        };
        // A button held keeps reporting when the pointer leaves the pane.
        let held = matches!(mouse.kind, MouseEventKind::Drag(_) | MouseEventKind::Up(_));
        let inside = self.area.contains(Position::new(mouse.column, mouse.row));
        if live.screen.offset() > 0 || !(held || inside) {
            return false;
        }
        let Some(event) = Mouse::of(mouse.kind) else {
            return false;
        };
        let cell = visible_cell(self.area, live.screen.size(), mouse.column, mouse.row);
        let view = live.screen.view();
        let bytes = report::report(
            event,
            mouse.modifiers,
            cell,
            view.mouse_protocol_mode(),
            view.mouse_protocol_encoding(),
        );
        match bytes {
            Some(bytes) => {
                self.send(&bytes);
                true
            }
            None => false,
        }
    }

    /// The web address on the cell under the pointer of the rows now shown, if there is one.
    pub fn link_at(&self, column: u16, row: u16) -> Option<String> {
        let State::Live(live) = &self.state else {
            return None;
        };
        if !self.area.contains(Position::new(column, row)) {
            return None;
        }
        let (row, col) = visible_cell(self.area, live.screen.size(), column, row);
        link::link_at(&live.screen, row, col)
    }

    /// The mouse went down: a new selection starts there and the old one is gone.
    pub fn begin_selection(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state {
            let at = cell_at(area, &live.screen, column, row);
            live.selection = Some(Selection::start(at));
        }
    }

    /// A double click: the word under the pointer is selected, and copied when the
    /// button comes up. On a blank the selection stays as the first press left it.
    pub fn select_word(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state {
            let at = cell_at(area, &live.screen, column, row);
            if let Some(word) = Selection::word_at(&live.screen, at) {
                live.selection = Some(word);
            }
        }
    }

    /// The mouse moved with the button down. Past the top or the bottom of the pane the
    /// history scrolls with it, as the selection of an editor does.
    pub fn extend_selection(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state
            && let Some(selection) = &mut live.selection
        {
            let rows = live.screen.size().rows;
            if row < area.top() {
                live.screen
                    .scroll_back(autoscroll_lines(area.top() - row, rows));
            } else if row >= area.bottom() {
                live.screen
                    .scroll_forward(autoscroll_lines(row - area.bottom() + 1, rows));
            }
            selection.extend(cell_at(area, &live.screen, column, row));
        }
    }

    pub fn clear_selection(&mut self) {
        if let State::Live(live) = &mut self.state {
            live.selection = None;
        }
    }

    /// What is selected, as text.
    pub fn selected_text(&mut self) -> Option<String> {
        let State::Live(live) = &mut self.state else {
            return None;
        };
        live.selection?.text(&mut live.screen)
    }
}

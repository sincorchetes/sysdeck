//! The mouse over one pane: reports for a program that asked for it, and sysdeck's own
//! selection.

use crossterm::event::{MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::{Pane, State};
use crate::{
    report::{self, Mouse},
    selection::{Cell, Selection},
    session::Size,
};

/// The cell of a screen of `size` drawn at `area` that is under the mouse. What is
/// outside the area counts as the nearest edge, so a drag that leaves the pane keeps
/// going up to its border.
fn cell_at(area: Rect, size: Size, column: u16, row: u16) -> Cell {
    Cell {
        row: row.saturating_sub(area.y).min(size.rows - 1),
        col: column.saturating_sub(area.x).min(size.cols - 1),
    }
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
        let cell = cell_at(self.area, live.screen.size(), mouse.column, mouse.row);
        let view = live.screen.view();
        let bytes = report::report(
            event,
            mouse.modifiers,
            (cell.row, cell.col),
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

    /// The mouse went down: a new selection starts there and the old one is gone.
    pub fn begin_selection(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state {
            let at = cell_at(area, live.screen.size(), column, row);
            live.selection = Some(Selection::start(at));
        }
    }

    /// The mouse moved with the button down.
    pub fn extend_selection(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state
            && let Some(selection) = &mut live.selection
        {
            selection.extend(cell_at(area, live.screen.size(), column, row));
        }
    }

    pub fn clear_selection(&mut self) {
        if let State::Live(live) = &mut self.state {
            live.selection = None;
        }
    }

    /// What is selected, as text.
    pub fn selected_text(&self) -> Option<String> {
        let State::Live(live) = &self.state else {
            return None;
        };
        live.selection.as_ref()?.text(live.screen.view())
    }
}

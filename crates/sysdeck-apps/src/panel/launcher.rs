//! The launcher: what is typed is the search, and a click or `Enter` starts the application.

use crossterm::event::KeyCode;

use super::AppsPanel;

/// The longest search, so the line cannot grow without end.
const MAX_SEARCH: usize = 64;
const PAGE: isize = 8;

impl AppsPanel {
    pub(super) fn launcher_key(&mut self, code: KeyCode) {
        self.notice = None;
        match code {
            KeyCode::Esc => self.release = true,
            KeyCode::Enter => self.launch_selected(),
            KeyCode::Down => self.step(1),
            KeyCode::Up => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Backspace => self.search(|text| {
                text.pop();
            }),
            KeyCode::Char(c) if !c.is_control() => self.search(|text| {
                if text.chars().count() < MAX_SEARCH {
                    text.push(c);
                }
            }),
            _ => {}
        }
    }

    /// `Ctrl` with `n` or `j` and `p` or `k` move, `u` empties the search.
    pub(super) fn launcher_chord(&mut self, key: char) {
        match key {
            'n' | 'j' => self.step(1),
            'p' | 'k' => self.step(-1),
            'u' => self.search(String::clear),
            'g' => self.ask_gpu(),
            _ => {}
        }
    }

    /// Changes the search and puts the cursor back on the first result.
    fn search(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.filter);
        self.selected = None;
        self.scroll.reset();
    }

    /// A click on a result chooses it, and in the launcher starts it; in the list of the
    /// panel it takes a second click on the same row, so one click only points.
    pub(super) fn click(&mut self, column: u16, row: u16) {
        let area = self.list_area;
        let inside =
            column >= area.x && column < area.right() && row >= area.y && row < area.bottom();
        if !inside {
            return;
        }
        let line = self.scroll.offset() + usize::from(row - area.y);
        let Some(at) = self.row_lines.iter().position(|l| *l == line) else {
            return;
        };
        let rows = self.rows();
        let Some(chosen) = rows.get(at).map(super::Row::key) else {
            return;
        };
        let again = self.selected.as_ref() == Some(&chosen);
        self.selected = Some(chosen);
        if self.compact || again {
            self.notice = None;
            self.launch_selected();
        }
    }
}

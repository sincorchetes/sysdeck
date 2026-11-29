//! The keys of the process view: moving the highlight, opening and closing the detail.

use crossterm::event::KeyCode;

use super::TasksPanel;

impl TasksPanel {
    /// A key in the process view while neither the filter nor a detail has the keyboard.
    pub(super) fn process_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => {
                if self.processes.open_detail() {
                    self.scroll.reset();
                }
            }
            other => {
                self.processes.navigate(other);
            }
        }
    }

    /// A key while a detail is open: a back key closes it, the scrolling keys scroll it.
    pub(super) fn detail_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc
            | KeyCode::Enter
            | KeyCode::Left
            | KeyCode::Char('h')
            | KeyCode::Char('q') => {
                self.processes.detail = None;
                self.scroll.reset();
            }
            other => {
                self.scroll.handle_key(other);
            }
        }
    }
}

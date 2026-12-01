//! Typing into the filter of the process view or of the tree.

use crossterm::event::KeyCode;

use super::{TasksPanel, View};

impl TasksPanel {
    /// The tree has a filter of its own; asking for it from the services goes to the
    /// process view's.
    pub(super) fn start_filter(&mut self) {
        if self.view != View::Cgroups {
            self.view = View::Processes;
        }
        self.processes.editing = true;
        self.reset_position();
    }

    /// The text being edited: the tree's in the tree, the process view's elsewhere.
    fn filter_text(&mut self) -> &mut String {
        match self.view {
            View::Cgroups => &mut self.cgroups.filter,
            _ => &mut self.processes.filter,
        }
    }

    /// A key typed while the filter is being edited. Enter keeps the text, Esc drops it.
    pub(super) fn edit_filter(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c) => self.filter_text().push(c),
            KeyCode::Backspace => {
                self.filter_text().pop();
            }
            KeyCode::Enter => self.processes.editing = false,
            KeyCode::Esc => {
                self.filter_text().clear();
                self.processes.editing = false;
            }
            _ => return,
        }
        self.reset_position();
    }
}

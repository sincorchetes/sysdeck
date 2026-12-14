//! What is asked of a [`Desktop`] about marks.

use super::Desktop;
use crate::WindowId;

impl Desktop {
    /// The focused window is given the mark `key`. False if there is no window or `key` cannot
    /// name a mark.
    pub fn mark_focused(&mut self, key: char) -> bool {
        match self.focused() {
            Some(window) => self.marks.set(key, window),
            None => false,
        }
    }

    /// Gives the focus to the window with the mark `key`, showing its workspace. False if no
    /// window has it, or it is put away.
    pub fn jump_to_mark(&mut self, key: char) -> bool {
        match self.marks.window(key) {
            Some(window) => self.focus_window(window),
            None => false,
        }
    }

    /// The marks of a window.
    pub fn marks_of(&self, window: WindowId) -> Vec<char> {
        self.marks.of(window)
    }
}

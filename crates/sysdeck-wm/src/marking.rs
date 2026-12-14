//! Marks and the scratchpad, as in i3. A mark is one letter or digit given to a window with one
//! key after the shortcut (`Alt+M`, then the key), and `Alt+'` and the key go back to it from
//! wherever the focus is. The scratchpad puts a window away (`Alt+Shift+minus`) and brings it
//! back floating (`Alt+minus`), and puts it away again.

use sysdeck_wm_tree::Scratched;

use crate::framing::inside;
use crate::state::State;

/// What the next key means, after the shortcut that asked for a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marking {
    /// The focused window is given the mark.
    Set,
    /// The window with the mark gets the focus.
    Jump,
}

impl State {
    /// Waits for the key that names the mark.
    pub fn wait_for_mark(&mut self, how: Marking) {
        self.marking = Some(how);
    }

    /// The key that named the mark came, or something that is not a name (which cancels).
    pub fn marked(&mut self, how: Marking, key: Option<char>) {
        let Some(key) = key else {
            return;
        };
        match how {
            Marking::Set => {
                if !self.desktop.mark_focused(key) {
                    eprintln!("sysdeck-wm: no window to mark {key}");
                }
            }
            Marking::Jump => {
                self.desktop.jump_to_mark(key);
            }
        }
    }

    /// The focused window is put away.
    pub fn put_in_scratchpad(&mut self) {
        self.desktop.to_scratchpad();
    }

    /// The window of the scratchpad with the focus is put away; otherwise the next one comes.
    pub fn show_scratchpad(&mut self) {
        let Some(screen) = self.work_area() else {
            return;
        };
        let three_fifths = |side: u32| side.saturating_mul(3).checked_div(5).unwrap_or(0);
        let area = screen.centred(three_fifths(screen.width), three_fifths(screen.height));
        if let Some(Scratched::Shown(window)) = self.desktop.scratchpad(area) {
            // A window that never floated has no size of its own yet.
            if self
                .desktop
                .floating_area(window)
                .is_some_and(|floated| floated == area)
            {
                self.ask_size(window, inside(area));
            }
        }
    }
}

#[cfg(test)]
mod tests;

//! The focus asked for by the bar, from the icon of a program that already has a window. The bar
//! writes one line in a file of the folder of the session (`sysdeck_monitors::focus`), and this
//! does what a click on the window would: the same as the request of a program to be activated,
//! which shows the workspace of the window and gives it the focus. The request is taken before
//! anything is done, it is never passed behind the lock, and the identifier is only followed if
//! a window has it now: the name is the bar's, and what it names is the compositor's to check.

use sysdeck_monitors::Folders;
use sysdeck_monitors::focus;

use crate::state::State;

impl State {
    /// Reads the request again, after one of the folders changed.
    pub fn follow_focus_request(&mut self) {
        if let Some(folders) = Folders::of_user(&self.socket) {
            self.follow_focus_request_in(&folders);
        }
    }

    fn follow_focus_request_in(&mut self, folders: &Folders) {
        let asked = focus::asked(folders);
        // Taken, so that it is not done twice, whatever comes of it: also what is not a request.
        let _ = focus::clear(folders);
        let Some(id) = asked else {
            return;
        };
        if self.lock.is_locked() {
            return eprintln!("sysdeck-wm: the focus is not moved behind the lock");
        }
        let Some(window) = self.toplevels.window_with_identifier(&id) else {
            return eprintln!("sysdeck-wm: there is no window to focus by that name");
        };
        if self.desktop.focus_window(window) {
            self.arrange();
        }
    }
}

#[cfg(test)]
mod tests;

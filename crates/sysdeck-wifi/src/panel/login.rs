//! What the keys do while the login of an 802.1X network is being typed.

use crossterm::event::KeyCode;

use super::WifiPanel;
use crate::prompt::Outcome;

impl WifiPanel {
    pub(super) fn answer_login(&mut self, code: KeyCode) {
        let Some(form) = self.login.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open | Outcome::NeedsLogin { .. } => {}
            Outcome::Cancelled => self.login = None,
            Outcome::Submit(command) => {
                self.login = None;
                self.send(command);
            }
        }
    }
}

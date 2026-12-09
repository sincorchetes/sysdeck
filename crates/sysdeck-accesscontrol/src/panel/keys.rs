//! The keys of the panel, whichever view is on.

use crossterm::event::KeyCode;
use sysdeck_core::security::mac::Mac;

use super::{AccessControlPanel, PAGE, View};

impl AccessControlPanel {
    /// A key press while the work area has the focus. A question or the filter box in the way
    /// takes every key.
    pub(super) fn keys(&mut self, code: KeyCode) {
        if self.pending.is_some() {
            return self.answer(code);
        }
        if self.booleans.form.is_some() {
            return self.type_filter(code);
        }
        match code {
            KeyCode::Char('m') => self.ask_mode(),
            KeyCode::Char('b') => self.switch_view(),
            KeyCode::Char('r') => self.read(),
            _ if self.view == View::Booleans => self.booleans_key(code),
            _ => self.refusals_key(code),
        }
    }

    /// `b`: from the refusals to the booleans and back. The booleans are SELinux's.
    fn switch_view(&mut self) {
        self.view = match self.view {
            View::Booleans => View::Refusals,
            View::Refusals if self.runs_selinux() => View::Booleans,
            View::Refusals => View::Refusals,
        };
    }

    fn runs_selinux(&self) -> bool {
        self.seen
            .as_ref()
            .is_some_and(|seen| matches!(seen.status.mac, Mac::SeLinux { .. }))
    }

    fn refusals_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            _ => {}
        }
    }
}

impl AccessControlPanel {
    /// The wheel moves the list that is on.
    pub(super) fn wheel(&mut self, by: isize) {
        match self.view {
            View::Booleans => self.boolean_step(by),
            View::Refusals => self.step(by),
        }
    }
}

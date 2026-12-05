//! The commands on the service under the cursor, and the yes the risky ones wait for.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::{dbus::UnitAction, units::Enablement};

use super::{Pending, ServicesPanel};
use crate::job::Command;

impl ServicesPanel {
    /// Asks for `command`, or sends it at once when it interrupts nothing.
    fn ask(&mut self, command: Command, question: Option<String>) {
        match question {
            Some(question) => self.pending = Some(Pending { question, command }),
            None => self.send(command),
        }
    }

    pub(super) fn control(&mut self, action: UnitAction) {
        let Some((unit, user)) = self.current().map(|s| (s.name.clone(), s.user)) else {
            return;
        };
        if self.current().is_some_and(|s| s.load == "not-loaded") && action != UnitAction::Restart {
            self.notice = Some((t!("not_loaded").into_owned(), false));
            return;
        }
        let question = action
            .needs_confirmation()
            .then(|| t!("confirm_action", action = t!(action.name()), unit = unit).into_owned());
        self.ask(Command::Control { unit, action, user }, question);
    }

    pub(super) fn enablement(&mut self, change: Enablement) {
        let Some(service) = self.current() else {
            return;
        };
        let (unit, user, masked) = (service.name.clone(), service.user, service.is_masked());
        let change = match (change, masked) {
            (Enablement::Mask, true) => Enablement::Unmask,
            (Enablement::Enable | Enablement::Disable, true) => {
                self.notice = Some((t!("is_masked").into_owned(), false));
                return;
            }
            (change, _) => change,
        };
        let question = change
            .needs_confirmation()
            .then(|| t!("confirm_change", change = t!(change.name()), unit = unit).into_owned());
        self.ask(Command::Enablement { unit, change, user }, question);
    }

    /// A key while the question waits for a yes.
    pub(super) fn answer(&mut self, code: KeyCode) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            self.send(pending.command);
        }
    }
}

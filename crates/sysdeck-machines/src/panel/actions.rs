//! The keys that change a machine. Each one pins the machine as the list shows it (its uuid, its
//! state and, if its definition is on screen, the hash of it); right before acting the work reads
//! it again and sends nothing if it is not the same (`sysdeck_libvirt::act`).

use super::MachinesPanel;
use crate::{
    job::ask,
    notice,
    work::{Read, Request},
};
use crossterm::event::KeyCode;
use std::sync::Arc;
use sysdeck_libvirt::{Action, DomainInfo, Pin};
use sysdeck_panel::Job;

/// An action that waits for `y`: the machine as the user saw it, and its name for the question.
pub struct Confirm {
    pub pin: Pin,
    pub action: Action,
    pub name: String,
}

impl MachinesPanel {
    pub(super) fn chosen_machine(&self) -> Option<&DomainInfo> {
        let chosen = self.chosen?;
        self.list().iter().find(|m| m.uuid() == chosen)
    }

    /// The machine as the user sees it now. The hash is there only if the definition is open.
    fn pin_of(&self, machine: &DomainInfo) -> Pin {
        let seen = self
            .open
            .as_ref()
            .filter(|open| open.uuid == machine.uuid())
            .and_then(|open| match &open.read {
                Some(Ok(Read::Shown(detail))) => Some(detail.hash),
                _ => None,
            });
        Pin::new(machine.uuid(), machine.state(), seen)
    }

    /// What a key asks for: refused at once if it makes no sense for the state on screen, asked
    /// first if it loses data, done otherwise.
    pub(super) fn on_action(&mut self, action: Action) -> Vec<Job> {
        let Some(machine) = self.chosen_machine() else {
            return vec![];
        };
        if !action.allowed_in(machine.state()) {
            self.notice = Some(notice::not_possible());
            return vec![];
        }
        let pin = self.pin_of(machine);
        if action.needs_confirmation() {
            let name = machine.name().as_str().to_owned();
            self.confirm = Some(Confirm { pin, action, name });
            return vec![];
        }
        vec![self.act(pin, action)]
    }

    /// `a`: the other of the two.
    pub(super) fn toggle_autostart(&mut self) -> Vec<Job> {
        let Some(machine) = self.chosen_machine() else {
            return vec![];
        };
        let action = Action::Autostart(!machine.autostart());
        self.on_action(action)
    }

    pub(super) fn answer_confirmation(&mut self, code: KeyCode) -> Vec<Job> {
        let Some(Confirm { pin, action, .. }) = self.confirm.take() else {
            return vec![];
        };
        match code {
            KeyCode::Char('y') => vec![self.act(pin, action)],
            _ => vec![],
        }
    }

    fn act(&self, pin: Pin, action: Action) -> Job {
        ask(Arc::clone(&self.hypervisor), Request::Act(pin, action))
    }
}

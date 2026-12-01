//! What the keys that make and delete bonds do.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::EthernetPanel;
use crate::{
    bond_form::{BondForm, Outcome},
    model::{LinkKind, Member},
    nm::Command,
};

impl EthernetPanel {
    /// Opens the form to make a bond out of the wired interfaces that are free: those that
    /// are not in a bond already and that NetworkManager has a device for.
    pub(super) fn new_bond(&mut self) {
        let free: Vec<Member> = self
            .links()
            .iter()
            .filter(|link| link.kind == LinkKind::Wired && link.master.is_none())
            .filter(|link| !link.path.is_empty())
            .map(|link| Member {
                name: link.name.clone(),
                path: link.path.clone(),
            })
            .collect();
        if free.is_empty() {
            self.notice = Some(t!("no_free_interfaces").into_owned());
            return;
        }
        let taken = self.links().iter().map(|link| link.name.clone()).collect();
        self.bond_form = Some(BondForm::new(free, taken));
    }

    pub(super) fn answer_bond_form(&mut self, code: KeyCode) {
        let Some(form) = self.bond_form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.bond_form = None,
            Outcome::Create(command) => {
                self.bond_form = None;
                self.send(command);
            }
        }
    }

    /// Asks before deleting the bond under the cursor.
    pub(super) fn ask_to_delete(&mut self) {
        self.deleting = self
            .current()
            .filter(|link| link.kind == LinkKind::Bond)
            .map(|link| link.name.clone());
    }

    pub(super) fn delete_bond(&mut self, name: String) {
        self.send(Command::DeleteBond { name });
    }
}

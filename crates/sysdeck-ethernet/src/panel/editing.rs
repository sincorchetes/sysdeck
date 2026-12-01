//! What the `e` key does: asks for the settings of an interface, opens the form with
//! them, and sends them back when the user confirms.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::netconf::IpConfig;
use sysdeck_panel::{FormOutcome, IpForm};

use super::{EthernetPanel, Target};
use crate::{model::LinkState, nm::Command};

impl EthernetPanel {
    /// Asks for the settings of the profile of the interface under the cursor, to edit.
    pub(super) fn edit(&mut self) {
        let Some(link) = self.current() else {
            return;
        };
        if let Some(bond) = &link.master {
            self.notice = Some(t!("member_of_a_bond", bond = bond).into_owned());
            return;
        }
        let Some(profile) = link.profile.clone() else {
            self.notice = Some(t!("no_profile_to_edit").into_owned());
            return;
        };
        if self.editing.is_some() {
            return;
        }
        let target = Target {
            interface: link.path.clone(),
            name: link.name.clone(),
            profile: profile.clone(),
            reapply: matches!(link.state, LinkState::Connected | LinkState::Connecting),
        };
        self.send(Command::Load { profile });
        if self.pending > 0 {
            self.editing = Some(target);
        }
    }

    /// The settings arrived: the form opens with them.
    pub(super) fn loaded(&mut self, result: Result<IpConfig, String>) {
        self.pending = self.pending.saturating_sub(1);
        match (result, &self.editing) {
            (Ok(settings), Some(target)) => {
                self.editor = Some(IpForm::new(target.name.clone(), &settings));
            }
            (Err(reason), _) => {
                self.editing = None;
                self.notice = Some(reason);
            }
            (Ok(_), None) => {}
        }
    }

    pub(super) fn answer_editor(&mut self, code: KeyCode) {
        let Some(form) = self.editor.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            FormOutcome::Open => {}
            FormOutcome::Cancelled => {
                self.close_editor();
            }
            FormOutcome::Apply(ip) => {
                if let Some(target) = self.close_editor() {
                    self.send(Command::Save {
                        interface: target.interface,
                        profile: target.profile,
                        ip: Box::new(ip),
                        reapply: target.reapply,
                    });
                }
            }
        }
    }

    /// Closes the form, giving back what it was editing.
    fn close_editor(&mut self) -> Option<Target> {
        self.editor = None;
        self.editing.take()
    }
}

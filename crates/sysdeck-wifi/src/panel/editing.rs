//! What the `e` key does: asks for the settings of a network's profile, opens the form with
//! them, and sends them back when the user confirms.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::netconf::Ipv4Settings;
use sysdeck_panel::{FormOutcome, Ipv4Form};

use super::{Target, WifiPanel};
use crate::nm::Command;

impl WifiPanel {
    /// Asks for the settings of the saved profile of the network under the cursor.
    pub(super) fn edit(&mut self) {
        let (Some(interface), Some(network)) = (self.interface(), self.current()) else {
            return;
        };
        let Some(profile) = network.saved.clone() else {
            self.notice = Some(t!("no_profile_to_edit").into_owned());
            return;
        };
        if self.editing.is_some() {
            return;
        }
        let target = Target {
            interface: interface.path.clone(),
            name: network.ssid.clone(),
            profile: profile.clone(),
            reapply: network.active,
        };
        self.send(Command::Load { profile });
        if self.pending > 0 {
            self.editing = Some(target);
        }
    }

    /// The settings arrived: the form opens with them.
    pub(super) fn loaded(&mut self, result: Result<Ipv4Settings, String>) {
        self.pending = self.pending.saturating_sub(1);
        match (result, &self.editing) {
            (Ok(settings), Some(target)) => {
                self.editor = Some(Ipv4Form::new(target.name.clone(), &settings));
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
            FormOutcome::Apply(ipv4) => {
                if let Some(target) = self.close_editor() {
                    self.send(Command::Save {
                        interface: target.interface,
                        profile: target.profile,
                        ipv4,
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

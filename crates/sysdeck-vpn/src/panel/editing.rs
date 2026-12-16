//! What the `e` key does: asks for the IP settings of a VPN, opens the form with them, and
//! sends them back when the user confirms.

use crossterm::event::KeyCode;
use sysdeck_core::netconf::IpConfig;
use sysdeck_panel::{FormOutcome, IpForm};

use super::{Target, VpnPanel};
use crate::{model::VpnState, nm::Command};

impl VpnPanel {
    /// Asks for the settings of the profile of the VPN under the cursor.
    pub(super) fn edit(&mut self) {
        let Some(vpn) = self.current() else {
            return;
        };
        if self.editing.is_some() {
            return;
        }
        let target = Target {
            profile: vpn.profile.clone(),
            name: vpn.name.clone(),
            plugin: None,
            reapply: matches!(vpn.state, VpnState::Connected | VpnState::Connecting),
        };
        self.send(Command::Load {
            profile: target.profile.clone(),
        });
        if self.pending > 0 {
            self.editing = Some(target);
        }
    }

    /// The settings arrived: the form opens with them.
    pub(super) fn loaded(&mut self, result: Result<Box<IpConfig>, String>) {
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

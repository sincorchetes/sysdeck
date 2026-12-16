//! What the `o` key does: asks for the options of the VPN's plugin, opens the form with
//! them, and sends them back when the user confirms.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::vpn_options::Options;

use super::{Target, VpnPanel};
use crate::{
    model::{Kind, VpnState},
    nm::Command,
    options::{OptionsForm, Outcome},
};

/// The options being edited: the VPN they were asked for, and then the form.
#[derive(Default)]
pub(super) struct Editing {
    target: Option<Target>,
    pub(super) form: Option<OptionsForm>,
}

impl VpnPanel {
    /// Asks for the options of the plugin of the VPN under the cursor.
    pub(super) fn edit_options(&mut self) {
        let Some(vpn) = self.current() else {
            return;
        };
        if self.options.target.is_some() {
            return;
        }
        if vpn.kind == Kind::WireGuard {
            self.notice = Some(t!("options_not_plugin").into_owned());
            return;
        }
        let reapply = matches!(vpn.state, VpnState::Connected | VpnState::Connecting);
        self.open_options(vpn.profile.clone(), vpn.name.clone(), reapply);
    }

    /// Asks for the options of this profile; the form opens when they come.
    pub(super) fn open_options(&mut self, profile: String, name: String, reapply: bool) {
        self.send(Command::LoadOptions {
            profile: profile.clone(),
        });
        if self.pending > 0 {
            self.options.target = Some(Target {
                profile,
                name,
                reapply,
            });
        }
    }

    /// The options arrived: the form opens with them.
    pub(super) fn options_loaded(&mut self, result: Result<Options, String>) {
        self.pending = self.pending.saturating_sub(1);
        match (result, &self.options.target) {
            (Ok(options), Some(target)) => {
                self.options.form = Some(OptionsForm::new(target.name.clone(), options));
            }
            (Err(reason), _) => {
                self.options.target = None;
                self.notice = Some(reason);
            }
            (Ok(_), None) => {}
        }
    }

    pub(super) fn answer_options(&mut self, code: KeyCode) {
        let Some(form) = self.options.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => {
                self.close_options();
            }
            Outcome::Apply(options) => {
                if let Some(target) = self.close_options() {
                    self.send(Command::SaveOptions {
                        profile: target.profile,
                        options,
                        reapply: target.reapply,
                    });
                }
            }
        }
    }

    /// Closes the form, giving back what it was editing.
    fn close_options(&mut self) -> Option<Target> {
        self.options.form = None;
        self.options.target.take()
    }
}

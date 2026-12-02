//! What the `o` key does: asks for how the saved network under the cursor behaves, opens
//! the form with it, and sends it back when the user confirms.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::wifi_settings::WifiSettings;
use sysdeck_panel::{OptionForm, OptionOutcome};

use super::{Target, WifiPanel};
use crate::{nm::Command, settings};

/// The network being adjusted: first the profile asked for, then the form.
#[derive(Default)]
pub(super) struct Adjusting {
    target: Option<Target>,
    original: Option<WifiSettings>,
    pub(super) form: Option<OptionForm>,
}

impl WifiPanel {
    /// Asks for the behavior of the saved profile of the network under the cursor.
    pub(super) fn adjust(&mut self) {
        let (Some(interface), Some(network)) = (self.interface(), self.current()) else {
            return;
        };
        let Some(profile) = network.saved.clone() else {
            self.notice = Some(t!("no_profile_to_edit").into_owned());
            return;
        };
        if self.behavior.target.is_some() {
            return;
        }
        let target = Target {
            interface: interface.path.clone(),
            name: network.ssid.clone(),
            profile: profile.clone(),
            reapply: network.active,
        };
        self.send(Command::LoadSettings { profile });
        if self.pending > 0 {
            self.behavior.target = Some(target);
        }
    }

    /// The settings arrived: the form opens with them.
    pub(super) fn behavior_loaded(&mut self, result: Result<Box<WifiSettings>, String>) {
        self.pending = self.pending.saturating_sub(1);
        match (result, &self.behavior.target) {
            (Ok(found), Some(target)) => {
                self.behavior.form = Some(settings::form(&target.name, &found));
                self.behavior.original = Some(*found);
            }
            (Err(reason), _) => {
                self.behavior.target = None;
                self.notice = Some(reason);
            }
            (Ok(_), None) => {}
        }
    }

    pub(super) fn answer_behavior(&mut self, code: KeyCode) {
        let (Some(form), Some(original)) = (self.behavior.form.as_mut(), &self.behavior.original)
        else {
            return;
        };
        match form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.close_behavior(),
            OptionOutcome::Review => match settings::read(form, original) {
                Ok(_) => form.ask(t!("settings_confirm").into_owned()),
                Err((row, reason)) => form.refuse(row, reason),
            },
            OptionOutcome::Apply => {
                if let Ok(chosen) = settings::read(form, original)
                    && let Some(target) = self.behavior.target.clone()
                {
                    self.close_behavior();
                    self.send(Command::SaveSettings {
                        interface: target.interface,
                        profile: target.profile,
                        settings: Box::new(chosen),
                        reapply: target.reapply,
                    });
                }
            }
        }
    }

    fn close_behavior(&mut self) {
        self.behavior = Adjusting::default();
    }
}

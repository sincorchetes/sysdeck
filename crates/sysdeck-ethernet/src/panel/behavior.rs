//! What the `o` key does: asks for how the saved profile of the interface behaves, opens
//! the form with it, and sends it back when the user confirms.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::wired_settings::WiredSettings;
use sysdeck_panel::{OptionForm, OptionOutcome};

use super::{EthernetPanel, Target};
use crate::{model::LinkState, nm::Command, settings};

/// The interface being adjusted: first the profile asked for, then the form with what the
/// profile said, which is what the form cannot show.
#[derive(Default)]
pub(super) struct Adjusting {
    target: Option<Target>,
    original: Option<WiredSettings>,
    pub(super) form: Option<OptionForm>,
}

impl EthernetPanel {
    /// Asks for the behavior of the profile of the interface under the cursor.
    pub(super) fn adjust(&mut self) {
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
        if self.behavior.target.is_some() {
            return;
        }
        let target = Target {
            interface: link.path.clone(),
            name: link.name.clone(),
            profile: profile.clone(),
            reapply: matches!(link.state, LinkState::Connected | LinkState::Connecting),
        };
        self.send(Command::LoadSettings { profile });
        if self.pending > 0 {
            self.behavior.target = Some(target);
        }
    }

    /// The settings arrived: the form opens with them.
    pub(super) fn behavior_loaded(&mut self, result: Result<Box<WiredSettings>, String>) {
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

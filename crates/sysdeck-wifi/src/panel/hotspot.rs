//! What the keys that share the connection and check it do.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::WifiPanel;
use crate::{hotspot::HotspotForm, nm::Command, prompt::Outcome};

impl WifiPanel {
    /// Starts asking how to share the connection, or stops sharing it.
    pub(super) fn toggle_hotspot(&mut self) {
        let (Some(snapshot), Some(interface)) = (self.snapshot(), self.interface()) else {
            return;
        };
        if !snapshot.enabled {
            self.notice = Some(t!("turn_on_first").into_owned());
        } else if snapshot.hotspot {
            let interface = interface.path.clone();
            self.send(Command::Disconnect { interface });
        } else {
            self.hotspot_form = Some(HotspotForm::new(interface.path.clone()));
        }
    }

    /// Asks NetworkManager to check the internet now.
    pub(super) fn check_connectivity(&mut self) {
        self.send(Command::CheckConnectivity);
    }

    pub(super) fn answer_hotspot(&mut self, code: KeyCode) {
        let Some(form) = self.hotspot_form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open | Outcome::NeedsLogin { .. } => {}
            Outcome::Cancelled => self.hotspot_form = None,
            Outcome::Submit(command) => {
                self.hotspot_form = None;
                self.send(command);
            }
        }
    }
}

//! What the keys that join and forget networks do.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::WifiPanel;
use crate::{
    model::{Network, Security},
    nm::Command,
    prompt::{Outcome, Prompt},
};

impl WifiPanel {
    pub(crate) fn current(&self) -> Option<&Network> {
        self.networks().get(self.cursor())
    }

    /// Joins the network under the cursor: with its profile when there is one, at once
    /// when it is open, and otherwise after asking for the password.
    pub(super) fn connect_selected(&mut self) {
        let (Some(interface), Some(network)) = (self.interface(), self.current()) else {
            return;
        };
        if network.active {
            return;
        }
        let interface = interface.path.clone();
        if let Some(profile) = network.saved.clone() {
            self.send(Command::Connect { interface, profile });
            return;
        }
        let access_point = network.path.clone();
        match network.security {
            Security::Open => self.send(Command::Join {
                interface,
                access_point,
                security: Security::Open,
                password: None,
            }),
            Security::Wep | Security::Enterprise => {
                self.notice = Some(t!("unsupported_security").into_owned());
            }
            security @ (Security::Wpa | Security::Wpa2 | Security::Wpa3) => {
                let name = network.ssid.clone();
                self.prompt = Some(Prompt::new(name, interface, access_point, security));
            }
        }
    }

    pub(super) fn answer_prompt(&mut self, code: KeyCode) {
        let Some(prompt) = self.prompt.as_mut() else {
            return;
        };
        match prompt.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.prompt = None,
            Outcome::Submit(command) => {
                self.prompt = None;
                self.send(command);
            }
        }
    }

    /// Asks before forgetting the saved profile of the network under the cursor.
    pub(super) fn ask_to_forget(&mut self) {
        self.forgetting = self
            .current()
            .filter(|network| network.saved.is_some())
            .map(|network| network.ssid.clone());
    }

    pub(super) fn forget(&mut self, name: &str) {
        let profile = self
            .networks()
            .iter()
            .find(|network| network.ssid == name)
            .and_then(|network| network.saved.clone());
        if let Some(profile) = profile {
            self.send(Command::Forget { profile });
        }
    }
}

//! What the keys that join and forget networks do.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{WifiPanel, login::Login};
use crate::{
    hidden::HiddenForm,
    model::{LinkState, Network, Security},
    nm::{Command, Target},
    prompt::{Outcome, Prompt},
};

impl WifiPanel {
    pub(super) fn toggle_radio(&mut self) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        if !snapshot.hardware_enabled {
            self.notice = Some(t!("hardware_off").into_owned());
            return;
        }
        let on = !snapshot.enabled;
        self.send(Command::Radio { on });
    }

    pub(super) fn scan(&mut self) {
        let (Some(snapshot), Some(interface)) = (self.snapshot(), self.interface()) else {
            return;
        };
        if !snapshot.enabled {
            self.notice = Some(t!("turn_on_first").into_owned());
            return;
        }
        let interface = interface.path.clone();
        self.send(Command::Scan { interface });
    }

    pub(super) fn disconnect(&mut self) {
        let Some(interface) = self.interface() else {
            return;
        };
        if matches!(
            interface.state,
            LinkState::Connected | LinkState::Connecting
        ) {
            let interface = interface.path.clone();
            self.send(Command::Disconnect { interface });
        }
    }

    pub(super) fn finish(&mut self, result: Result<(), String>) {
        self.pending = self.pending.saturating_sub(1);
        if let Err(reason) = result {
            self.notice = Some(reason);
        }
    }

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
            security @ (Security::Open | Security::Owe) => self.send(Command::Join {
                interface,
                access_point,
                security,
                password: None,
                keep: false,
            }),
            security @ (Security::Enterprise | Security::Wpa3Enterprise) => {
                let (name, target) = (network.ssid.clone(), Target::AccessPoint(access_point));
                self.login = Some(Login::new(name, interface, target, security));
            }
            security => {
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
            Outcome::Open | Outcome::NeedsLogin { .. } => {}
            Outcome::Cancelled => self.prompt = None,
            Outcome::Submit(command) => {
                self.prompt = None;
                self.send(command);
            }
        }
    }

    /// Opens the form for a network that does not announce its name.
    pub(super) fn add_hidden(&mut self) {
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        if !snapshot.enabled {
            self.notice = Some(t!("turn_on_first").into_owned());
            return;
        }
        if let Some(interface) = self.interface() {
            self.hidden = Some(HiddenForm::new(interface.path.clone()));
        }
    }

    pub(super) fn answer_hidden(&mut self, code: KeyCode) {
        let Some(form) = self.hidden.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.hidden = None,
            Outcome::Submit(command) => {
                self.hidden = None;
                self.send(command);
            }
            Outcome::NeedsLogin {
                interface,
                name,
                security,
            } => {
                self.hidden = None;
                let target = Target::Hidden(name.clone());
                self.login = Some(Login::new(name, interface, target, security));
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
        let saved = self
            .networks()
            .iter()
            .find(|network| network.ssid == name)
            .and_then(|network| Some((network.saved.clone()?, network.saved_uuid.clone()?)));
        if let Some((profile, uuid)) = saved {
            self.send(Command::Forget { profile, uuid });
        }
    }
}

//! What the keys do while the login of an 802.1X network is being typed.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LoginForm, LoginOutcome};

use super::WifiPanel;
use crate::{
    model::Security,
    nm::{Command, Target},
};

/// The login being typed and the network it is for.
pub(crate) struct Login {
    pub(super) form: LoginForm,
    interface: String,
    target: Target,
    security: Security,
}

impl Login {
    pub(crate) fn new(name: String, interface: String, target: Target, security: Security) -> Self {
        // The 192-bit suite of WPA3 only works with certificates.
        let certificate_only = security == Security::Wpa3Enterprise;
        Self {
            form: LoginForm::new(
                t!("login_title", name = name).into_owned(),
                certificate_only,
            ),
            interface,
            target,
            security,
        }
    }
}

impl WifiPanel {
    pub(super) fn answer_login(&mut self, code: KeyCode) {
        let Some(login) = self.login.as_mut() else {
            return;
        };
        match login.form.handle_key(code) {
            LoginOutcome::Open => {}
            LoginOutcome::Cancelled => self.login = None,
            LoginOutcome::Submit(eap) => {
                let command = Command::JoinEnterprise {
                    interface: login.interface.clone(),
                    target: login.target.clone(),
                    security: login.security,
                    login: Box::new(eap),
                };
                self.login = None;
                self.send(command);
            }
        }
    }
}

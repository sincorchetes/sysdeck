//! What the `L` key does: opens the form where the profile of an interface is made to log
//! in (802.1X, as on networks that ask for a user or a certificate), and sends the login.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LoginForm, LoginOutcome};

use super::{EthernetPanel, Target};
use crate::{model::LinkState, nm::Command};

/// The login being typed and the interface whose profile it is for.
pub(crate) struct Login {
    form: LoginForm,
    target: Target,
}

impl Login {
    pub(super) fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        self.form.draw(frame, area);
    }
}

impl EthernetPanel {
    /// Opens the form for the profile of the interface under the cursor.
    pub(super) fn ask_for_login(&mut self) {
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
        let target = Target {
            interface: link.path.clone(),
            name: link.name.clone(),
            profile,
            reapply: matches!(link.state, LinkState::Connected | LinkState::Connecting),
        };
        let title = t!("login_title", name = target.name).into_owned();
        self.login = Some(Login {
            form: LoginForm::new(title, false),
            target,
        });
    }

    pub(super) fn answer_login(&mut self, code: KeyCode) {
        let Some(login) = self.login.as_mut() else {
            return;
        };
        match login.form.handle_key(code) {
            LoginOutcome::Open => {}
            LoginOutcome::Cancelled => self.login = None,
            LoginOutcome::Submit(eap) => {
                let command = Command::SaveLogin {
                    interface: login.target.interface.clone(),
                    profile: login.target.profile.clone(),
                    login: Box::new(eap),
                    reapply: login.target.reapply,
                };
                self.login = None;
                self.send(command);
            }
        }
    }
}

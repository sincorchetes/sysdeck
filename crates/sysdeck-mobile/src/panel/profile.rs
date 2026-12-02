//! What the keys that make, change and delete profiles do: the form, its checks and the
//! command.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::gsm_profile::{
    GsmProfile, Invalid, MAX_APN, MAX_NUMBER, MAX_TEXT, PIN_LENGTH, validate,
};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::MobilePanel;
use crate::{model::Row, nm::Command};

/// The rows, in the order of the form.
pub(super) const NAME: usize = 0;
pub(super) const APN: usize = 1;
pub(super) const USERNAME: usize = 2;
pub(super) const PASSWORD: usize = 3;
pub(super) const PIN: usize = 4;
pub(super) const HOME_ONLY: usize = 5;
pub(super) const NUMBER: usize = 6;

/// The box where a profile is made or changed: `target` is the profile being changed, or
/// `None` for a new one.
pub(crate) struct ProfileForm {
    pub(super) form: OptionForm,
    target: Option<String>,
}

impl ProfileForm {
    pub(super) fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        self.form.draw(frame, area);
    }

    fn new(profile: Option<&GsmProfile>, target: Option<String>) -> Self {
        let blank =
            |p: Option<&GsmProfile>, f: fn(&GsmProfile) -> String| p.map(f).unwrap_or_default();
        let keep = if target.is_some() {
            t!("profile_unchanged")
        } else {
            t!("profile_none")
        };
        let rows = vec![
            OptionRow::text(
                t!("profile_name"),
                blank(profile, |p| p.name.clone()),
                plain,
                MAX_TEXT,
                "",
            ),
            OptionRow::text(
                t!("profile_apn"),
                blank(profile, |p| p.apn.clone()),
                apn_char,
                MAX_APN,
                t!("profile_from_operator"),
            ),
            OptionRow::text(
                t!("profile_user"),
                blank(profile, |p| p.username.clone()),
                plain,
                MAX_TEXT,
                t!("profile_none"),
            ),
            OptionRow::secret(t!("profile_password"), MAX_TEXT, keep.clone()),
            OptionRow::secret(t!("profile_pin"), *PIN_LENGTH.end(), keep),
            OptionRow::toggle(
                t!("profile_home_only"),
                profile.is_some_and(|p| p.home_only),
            ),
            OptionRow::text(
                t!("profile_number"),
                blank(profile, |p| p.number.clone()),
                number_char,
                MAX_NUMBER,
                t!("profile_default"),
            ),
        ];
        let title = match profile {
            Some(p) => t!("profile_edit_title", name = p.name),
            None => t!("profile_new_title"),
        };
        Self {
            form: OptionForm::new(title, rows),
            target,
        }
    }

    /// What the rows say. A password or PIN left empty is `None`: it keeps the one the
    /// profile has.
    fn profile(&self) -> GsmProfile {
        let secret = |row| Some(self.form.typed(row).to_owned()).filter(|text| !text.is_empty());
        GsmProfile {
            name: self.form.typed(NAME).to_owned(),
            apn: self.form.typed(APN).to_owned(),
            username: self.form.typed(USERNAME).to_owned(),
            password: secret(PASSWORD),
            pin: secret(PIN),
            home_only: self.form.toggled(HOME_ONLY),
            number: self.form.typed(NUMBER).to_owned(),
        }
    }

    /// The command for what the rows say, or the row to blame and why not.
    fn command(&self) -> Result<Command, (usize, String)> {
        let profile = self.profile();
        validate(&profile).map_err(blame)?;
        Ok(match &self.target {
            Some(path) => Command::Save {
                path: path.clone(),
                profile: Box::new(profile),
            },
            None => Command::Create {
                profile: Box::new(profile),
            },
        })
    }
}

fn plain(c: char) -> bool {
    !c.is_control()
}

fn apn_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':')
}

fn number_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '*' | '#' | '+')
}

/// The row a refusal is about, and what to tell the user.
fn blame(invalid: Invalid) -> (usize, String) {
    let (row, key) = match invalid {
        Invalid::Name => (NAME, "profile_bad_name"),
        Invalid::Apn => (APN, "profile_bad_apn"),
        Invalid::Username => (USERNAME, "profile_bad_text"),
        Invalid::Password => (PASSWORD, "profile_bad_text"),
        Invalid::Pin => (PIN, "profile_bad_pin"),
        Invalid::Number => (NUMBER, "profile_bad_number"),
    };
    (row, t!(key).into_owned())
}

impl MobilePanel {
    /// Opens the form for a new profile.
    pub(super) fn new_profile(&mut self) {
        self.profile_form = Some(ProfileForm::new(None, None));
    }

    /// Asks for the profile under the cursor, to edit it.
    pub(super) fn edit_profile(&mut self) {
        let Some(Row::Profile(at)) = self.current() else {
            return;
        };
        let Some(path) = self.profile(at).map(|p| p.path.clone()) else {
            return;
        };
        if self.editing.is_some() {
            return;
        }
        self.send(Command::Load { path: path.clone() });
        if self.pending > 0 {
            self.editing = Some(path);
        }
    }

    /// The profile arrived: the form opens with it.
    pub(super) fn loaded(&mut self, result: Result<Box<GsmProfile>, String>) {
        self.pending = self.pending.saturating_sub(1);
        match (result, self.editing.take()) {
            (Ok(profile), Some(path)) => {
                self.profile_form = Some(ProfileForm::new(Some(&profile), Some(path)));
            }
            (Err(reason), _) => self.notice = Some(reason),
            (Ok(_), None) => {}
        }
    }

    pub(super) fn answer_profile_form(&mut self, code: KeyCode) {
        let Some(open) = self.profile_form.as_mut() else {
            return;
        };
        match open.form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.profile_form = None,
            OptionOutcome::Review => match open.command() {
                Ok(_) => open.form.ask(t!("profile_confirm").into_owned()),
                Err((row, reason)) => open.form.refuse(row, reason),
            },
            OptionOutcome::Apply => {
                if let Ok(command) = open.command() {
                    self.profile_form = None;
                    self.send(command);
                }
            }
        }
    }
}

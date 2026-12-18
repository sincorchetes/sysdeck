//! What the keys do, by what the keyring is in.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{
    KeyringPanel,
    forms::{Form, Outcome},
};
use crate::{job::Command, model::Vault};

impl KeyringPanel {
    /// A key with nothing open: what it does depends on whether there is a vault and whether it
    /// is open.
    pub(super) fn act(&mut self, code: KeyCode) {
        match (self.vault(), code) {
            (_, KeyCode::Char('r')) => {
                self.send(Command::Refresh);
            }
            (Vault::Missing, KeyCode::Enter | KeyCode::Char('n' | 'u')) => {
                self.form = Some(Form::create());
            }
            (Vault::Locked, KeyCode::Enter | KeyCode::Char('u')) => {
                self.form = Some(Form::unlock());
            }
            (Vault::Unlocked, code) => self.act_unlocked(code),
            _ => {}
        }
    }

    fn act_unlocked(&mut self, code: KeyCode) {
        // The second `R` is the one right after the first, and no other key between them.
        let asked = std::mem::take(&mut self.discarding);
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Enter | KeyCode::Char('c') => self.copy(),
            KeyCode::Char('a') => self.form = Some(Form::add()),
            KeyCode::Char('e') => self.form = self.current().cloned().map(Form::edit),
            KeyCode::Char('x') => self.deleting = self.current().cloned(),
            KeyCode::Char('P') => self.form = Some(Form::password()),
            KeyCode::Char('i') => self.form = Some(Form::import()),
            KeyCode::Char('E') => self.form = Some(Form::export()),
            KeyCode::Char('l') => self.toggle_login_slot(),
            KeyCode::Char('L') => {
                self.send(Command::Lock);
            }
            // The way out of a file that changed under the keyring: it is read again, and the
            // password is asked for it. Locking drops what was kept apart, and the file may be
            // gone or unreadable by then, so with something kept apart it asks first.
            KeyCode::Char('R') if self.kept_apart && !asked => {
                self.discarding = true;
                self.notice = Some(t!("confirm_discard").into_owned());
            }
            KeyCode::Char('R') if self.send(Command::Lock) => self.form = Some(Form::unlock()),
            _ => {}
        }
    }

    /// Makes the password of the login open the keyring too (asking for it), or stops it.
    fn toggle_login_slot(&mut self) {
        if self.login_slot() {
            self.send(Command::RemoveLoginSlot);
        } else {
            self.form = Some(Form::login_slot());
        }
    }

    /// Puts the secret of the entry, or the code of a one-time one, on the clipboard.
    fn copy(&mut self) {
        let Some(item) = self.current() else { return };
        let command = Command::Copy {
            id: item.id.clone(),
            name: item.name.clone(),
            code: item.kind == "totp",
        };
        self.send(command);
    }

    pub(super) fn answer_form(&mut self, code: KeyCode) {
        let Some(form) = &mut self.form else { return };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.form = None,
            Outcome::Send(command) => {
                if self.send(command) {
                    self.form = None;
                }
            }
        }
    }

    pub(super) fn answer_delete(&mut self, code: KeyCode) {
        let Some(item) = self.deleting.take() else {
            return;
        };
        if code == KeyCode::Char('y') {
            self.send(Command::Delete {
                id: item.id,
                name: item.name,
            });
        }
    }
}

//! What each key of the panel does to the key under the cursor.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{
    SshKeysPanel,
    forms::{Form, Outcome},
};
use crate::{job::Command, model::Private, secret::Passphrase};

impl SshKeysPanel {
    pub(super) fn copy(&mut self) {
        if let Some((name, line)) = self
            .current()
            .map(|key| (key.name.clone(), key.public_line.clone()))
        {
            self.info = Some(t!("copied", name = name).into_owned());
            self.clipboard = Some(line);
        }
    }

    pub(super) fn add_to_agent(&mut self) {
        let Some(key) = self.current() else {
            return;
        };
        let (target, private) = (self.target(), key.private);
        match (target, private) {
            (_, Private::Missing) => self.notice = Some(t!("fail_no_private").into_owned()),
            (Some(target), Private::Locked) => self.form = Some(Form::unlock(target)),
            (Some(target), Private::Open) => {
                self.send(Command::AddToAgent {
                    name: target.name,
                    fingerprint: target.fingerprint,
                    passphrase: Passphrase::default(),
                });
            }
            (None, _) => {}
        }
    }

    pub(super) fn remove_from_agent(&mut self) {
        if let Some(target) = self.target() {
            self.send(Command::RemoveFromAgent {
                name: target.name,
                fingerprint: target.fingerprint,
            });
        }
    }

    pub(super) fn open_passphrase(&mut self) {
        let (Some(target), Some(key)) = (self.target(), self.current()) else {
            return;
        };
        if key.private == Private::Missing {
            self.notice = Some(t!("fail_no_private").into_owned());
        } else {
            let locked = key.private == Private::Locked;
            self.form = Some(Form::passphrase(target, locked));
        }
    }

    pub(super) fn open_comment(&mut self) {
        if let (Some(target), Some(key)) = (self.target(), self.current()) {
            self.form = Some(Form::comment(target, &key.comment));
        }
    }

    pub(super) fn open_generate(&mut self) {
        let taken = self.keys().iter().map(|key| key.name.clone()).collect();
        self.form = Some(Form::generate(taken, &self.comment));
    }

    pub(super) fn answer_form(&mut self, code: KeyCode) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.form = None,
            Outcome::Send(command) => {
                self.form = None;
                self.send(command);
            }
        }
    }

    pub(super) fn answer_delete(&mut self, code: KeyCode) {
        if let Some(target) = self.deleting.take()
            && code == KeyCode::Char('y')
        {
            self.send(Command::Delete {
                name: target.name,
                fingerprint: target.fingerprint,
            });
        }
    }
}

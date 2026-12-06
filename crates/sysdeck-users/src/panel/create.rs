//! Making a user: a form, checked before anything is asked of AccountsService.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::UsersPanel;
use crate::{
    accounts::Action,
    model::{MAX_NAME, MAX_TEXT, valid_full_name, valid_name},
};

const NAME: usize = 0;
const FULL_NAME: usize = 1;
const ADMIN: usize = 2;

fn name_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-')
}

fn line_char(c: char) -> bool {
    !c.is_control() && c != ':'
}

impl UsersPanel {
    pub(super) fn new_user(&mut self) {
        if self.snapshot.is_none() {
            return;
        }
        let rows = vec![
            OptionRow::text(t!("row_name"), "", name_char, MAX_NAME, t!("row_empty")),
            OptionRow::text(
                t!("row_full_name"),
                "",
                line_char,
                MAX_TEXT,
                t!("row_empty"),
            ),
            OptionRow::toggle(t!("row_admin"), false),
        ];
        self.creating =
            Some(OptionForm::new(t!("create_title"), rows).with_hint(t!("create_hint")));
    }

    pub(super) fn create_key(&mut self, code: KeyCode) {
        let Some(form) = self.creating.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.creating = None,
            OptionOutcome::Review => self.review_create(),
            OptionOutcome::Apply => self.apply_create(),
        }
    }

    /// Checks what was typed, and asks for a yes or says what is wrong.
    fn review_create(&mut self) {
        let taken = |name: &str| self.snapshot.as_ref().is_some_and(|s| s.name_taken(name));
        let Some(form) = self.creating.as_ref() else {
            return;
        };
        let name = form.typed(NAME).to_owned();
        let verdict = if !valid_name(&name) {
            Some((NAME, t!("name_invalid")))
        } else if taken(&name) {
            Some((NAME, t!("name_taken")))
        } else if !valid_full_name(form.typed(FULL_NAME)) {
            Some((FULL_NAME, t!("full_name_invalid")))
        } else {
            None
        };
        let admin = form.toggled(ADMIN);
        let key = match (self.declarative, admin) {
            (true, _) => "create_question_nixos",
            (false, true) => "create_question_admin",
            (false, false) => "create_question",
        };
        let question = t!(key, name = name);
        if let Some(form) = self.creating.as_mut() {
            match verdict {
                Some((row, why)) => form.refuse(row, why),
                None => form.ask(question),
            }
        }
    }

    fn apply_create(&mut self) {
        let Some(form) = self.creating.take() else {
            return;
        };
        let action = Action::Create {
            name: form.typed(NAME).to_owned(),
            full_name: form.typed(FULL_NAME).trim().to_owned(),
            admin: form.toggled(ADMIN),
        };
        // The check is made again where the action is built: nothing else stands before the bus.
        if let Action::Create {
            name, full_name, ..
        } = &action
            && (!valid_name(name) || !valid_full_name(full_name))
        {
            return;
        }
        // On a declarative system the accounts are declared in the configuration, so nothing is
        // made: the lines for it are what the panel gives.
        if self.declarative {
            if let Action::Create {
                name,
                full_name,
                admin,
            } = action
            {
                self.suggestion = Some(crate::nixos::suggestion(&name, &full_name, admin));
                self.notice = Some((t!("suggested", name = name).into_owned(), true));
            }
            return;
        }
        self.send(action);
    }
}

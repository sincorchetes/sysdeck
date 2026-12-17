//! The boxes of a password: the first of a keyring and the new one of an open one.

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow};

use super::{Outcome, secret};
use crate::{job::Command, secret::Secret};

/// The box of a new password, twice. For a new keyring it also asks what the keyring opens with:
/// the password of the login (the default) or only this one.
pub(super) fn new_password(title: std::borrow::Cow<'static, str>, opens_with: bool) -> OptionForm {
    let mut rows = vec![
        secret(t!("form_password").into_owned()),
        secret(t!("form_again").into_owned()),
        OptionRow::fixed(t!("form_strength"), ""),
    ];
    if opens_with {
        let choices = vec![
            t!("opens_with_login").into_owned(),
            t!("opens_with_own").into_owned(),
        ];
        rows.push(OptionRow::choice(t!("form_opens_with"), choices, 0));
    }
    OptionForm::new(title, rows).with_hint(t!("form_password_hint"))
}

/// What a new keyring is made with: the password twice, and whether it is the one of the login.
pub(super) fn review_create(form: &mut OptionForm) -> Outcome {
    if !password_is_there_twice(form) {
        return Outcome::Open;
    }
    Outcome::Send(Command::Create {
        password: Secret::new(form.typed(0)),
        login: form.chosen(3) == 0,
    })
}

pub(super) fn review_password(form: &mut OptionForm, send: fn(Secret) -> Command) -> Outcome {
    if !password_is_there_twice(form) {
        return Outcome::Open;
    }
    Outcome::Send(send(Secret::new(form.typed(0))))
}

/// Whether a password was typed and typed again the same; if not, the box says which is wrong.
fn password_is_there_twice(form: &mut OptionForm) -> bool {
    if form.typed(0).is_empty() {
        form.refuse(0, t!("form_empty"));
        return false;
    }
    if form.typed(0) != form.typed(1) {
        form.refuse(1, t!("form_mismatch"));
        return false;
    }
    true
}

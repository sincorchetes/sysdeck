//! The box of an export: where to write the file, and the password that protects it, twice.

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow};

use super::{Outcome, is_text, secret};
use crate::{job::Command, secret::Secret};

/// Longest path typed.
const MAX_PATH: usize = 1024;
/// Row of the strength under the two passwords.
pub(super) const STRENGTH_ROW: usize = 3;

pub(super) fn export_form() -> OptionForm {
    let rows = vec![
        OptionRow::text(t!("form_export_path"), "", is_text, MAX_PATH, t!("none")),
        secret(t!("form_password").into_owned()),
        secret(t!("form_again").into_owned()),
        OptionRow::fixed(t!("form_strength"), ""),
    ];
    OptionForm::new(t!("form_export_title"), rows).with_hint(t!("form_export_hint"))
}

pub(super) fn review_export(form: &mut OptionForm) -> Outcome {
    let path = form.typed(0).trim().to_owned();
    if path.is_empty() {
        form.refuse(0, t!("form_empty"));
        return Outcome::Open;
    }
    if form.typed(1).is_empty() {
        form.refuse(1, t!("form_empty"));
        return Outcome::Open;
    }
    if form.typed(1) != form.typed(2) {
        form.refuse(2, t!("form_mismatch"));
        return Outcome::Open;
    }
    Outcome::Send(Command::Export {
        path,
        password: Secret::new(form.typed(1)),
    })
}

//! The boxes of an import: the file, and what is in it before anything is written.

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow};

use super::{Outcome, is_text};
use crate::{
    import::{Policy, Preview},
    job::Command,
};

/// Longest path typed.
const MAX_PATH: usize = 1024;
/// Row of the choice in the box of a preview.
pub(super) const POLICY_ROW: usize = 6;

pub(super) fn path_form() -> OptionForm {
    let rows = vec![OptionRow::text(
        t!("form_import_path"),
        "",
        is_text,
        MAX_PATH,
        t!("none"),
    )];
    OptionForm::new(t!("form_import_title"), rows).with_hint(t!("form_import_hint"))
}

pub(super) fn review_path(form: &mut OptionForm) -> Outcome {
    let path = form.typed(0).trim().to_owned();
    if path.is_empty() {
        form.refuse(0, t!("form_empty"));
        return Outcome::Open;
    }
    Outcome::Send(Command::ReadImport { path })
}

fn policy_word(policy: Policy) -> String {
    match policy {
        Policy::Skip => t!("policy_skip"),
        Policy::Replace => t!("policy_replace"),
        Policy::KeepBoth => t!("policy_both"),
    }
    .into_owned()
}

/// What is in the file, in numbers (never a name or a password), and what to do with what is
/// there already.
pub(super) fn preview_form(preview: &Preview) -> OptionForm {
    let count = |label: String, value: usize| OptionRow::fixed(label, value.to_string());
    let left_out = preview.other_types + preview.unusable;
    let rows = vec![
        OptionRow::fixed(t!("import_format"), preview.format.clone()),
        count(t!("import_entries").into_owned(), preview.candidates.len()),
        count(t!("import_codes").into_owned(), preview.codes),
        count(t!("import_present").into_owned(), preview.present),
        count(t!("import_weak").into_owned(), preview.weak),
        count(t!("import_left_out").into_owned(), left_out),
        OptionRow::choice(
            t!("import_policy"),
            Policy::ALL.map(policy_word).to_vec(),
            0,
        ),
    ];
    OptionForm::new(t!("form_preview_title"), rows).with_hint(t!("form_preview_hint"))
}

pub(super) fn review_preview(preview: &Preview, form: &mut OptionForm) -> Outcome {
    let policy = Policy::ALL
        .get(form.chosen(POLICY_ROW))
        .copied()
        .unwrap_or_default();
    let items = preview.plan(policy);
    if items.is_empty() {
        form.refuse(POLICY_ROW, t!("import_nothing"));
        return Outcome::Open;
    }
    Outcome::Send(Command::Import { items })
}

//! The box of an entry, new or old: its rows, the strength under the secret and what is sent.

use std::collections::BTreeMap;

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow};

use super::{KINDS, MAX_NOTES, Outcome, secret, text};
use crate::{
    job::{Command, Fields},
    model::{Item, MAX_TEXT},
    secret::Secret,
};

/// The rows of the box of an entry: name, user, address, secret, notes and the strength.
pub(super) fn entry_rows(name: &str, user: &str, url: &str) -> Vec<OptionRow> {
    vec![
        text(t!("form_name").into_owned(), name, MAX_TEXT),
        text(t!("form_user").into_owned(), user, MAX_TEXT),
        text(t!("form_url").into_owned(), url, MAX_TEXT),
        secret(t!("form_secret").into_owned()),
        text(t!("form_notes").into_owned(), "", MAX_NOTES),
        OptionRow::fixed(t!("form_strength"), ""),
    ]
}

/// Row of the strength in the box of a new entry (the kind is the first row) and of an old one.
pub(super) const NEW_STRENGTH: usize = 6;
pub(super) const EDIT_STRENGTH: usize = 5;

/// How strong the secret in row `at` is, if what is kept is a password.
pub(super) fn strength(form: &OptionForm, at: usize, own: &[String], password: bool) -> String {
    if !password || form.typed(at).is_empty() {
        return String::new();
    }
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    sysdeck_strength::describe(form.typed(at), &own)
}

/// The attributes typed in a box, over the ones the entry already has.
pub(super) fn attributes(
    old: &BTreeMap<String, String>,
    user: &str,
    url: &str,
) -> BTreeMap<String, String> {
    let mut attributes = old.clone();
    for (name, value) in [("user", user.trim()), ("url", url.trim())] {
        if value.is_empty() {
            attributes.remove(name);
        } else {
            attributes.insert(name.to_owned(), value.to_owned());
        }
    }
    attributes
}

pub(super) fn review_add(form: &mut OptionForm) -> Outcome {
    let name = form.typed(1).trim().to_owned();
    if name.is_empty() {
        form.refuse(1, t!("form_name_empty"));
        return Outcome::Open;
    }
    if form.typed(4).is_empty() {
        form.refuse(4, t!("form_empty"));
        return Outcome::Open;
    }
    let kind = KINDS
        .get(form.chosen(0))
        .map_or("password", |(kind, _)| kind);
    Outcome::Send(Command::Add {
        kind: (*kind).to_owned(),
        fields: Fields {
            name,
            attributes: attributes(&BTreeMap::new(), form.typed(2), form.typed(3)),
            secret: Some(Secret::new(form.typed(4))),
            notes: Some(Secret::new(form.typed(5))),
        },
    })
}

pub(super) fn review_edit(item: &Item, form: &mut OptionForm) -> Outcome {
    let name = form.typed(0).trim().to_owned();
    if name.is_empty() {
        form.refuse(0, t!("form_name_empty"));
        return Outcome::Open;
    }
    let keep = |typed: &str| (!typed.is_empty()).then(|| Secret::new(typed));
    Outcome::Send(Command::Change {
        id: item.id.clone(),
        fields: Fields {
            name,
            attributes: attributes(&item.attributes, form.typed(1), form.typed(2)),
            secret: keep(form.typed(3)),
            notes: keep(form.typed(4)),
        },
    })
}

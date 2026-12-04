//! Editing a repository that is there: its section is read (the files are readable by all) and
//! shown as it is, a row for each key, and what would change is shown before and after. Only a
//! `y` sends it to `sysdeck-repod`, which asks for the password and changes only that section.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::repository::{
    Refusal, apt,
    edit::{Changes, LOCKED, MAX_CHANGES, MIRRORS, Refused, Section},
};
use sysdeck_packagekit::clean;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::{PackagesPanel, Stage};
use crate::{act::Act, job::Request};

const ADDRESS: &str = "baseurl";
/// Longest value of a key.
const MAX_VALUE: usize = 500;

pub struct EditRepo {
    id: String,
    /// The key and the value of each row, as the repository says them.
    old: Vec<(String, String)>,
    /// The apt entry being edited; `None` for a section of dnf.
    apt: Option<apt::Entry>,
    pub(crate) form: OptionForm,
}

/// The keys of the section as they are, and `baseurl` after the name when there is none.
fn entries(section: &Section) -> Vec<(String, String)> {
    let mut entries = section.entries.clone();
    entries.truncate(MAX_CHANGES);
    if section.value(ADDRESS).is_none() {
        let after = entries.iter().position(|(k, _)| k == "name");
        let at = after.map_or(0, |at| at + 1);
        entries.insert(at, (ADDRESS.to_owned(), String::new()));
    }
    entries
}

/// Whether a key is only shown: it decides what is trusted, or sysdeck does not know it.
fn locked(key: &str, apt: bool) -> bool {
    if apt {
        !apt::editable(key)
    } else {
        LOCKED.contains(&key)
    }
}

fn form(id: &str, rows: &[(String, String)], commented: Option<&str>, apt: bool) -> OptionForm {
    let rows = rows
        .iter()
        .map(|(key, value)| {
            if locked(key, apt) {
                return OptionRow::fixed(key.clone(), value.clone());
            }
            let empty = match commented {
                Some(url) if key == ADDRESS => t!("edit_commented", url = url).into_owned(),
                _ => t!("edit_empty").into_owned(),
            };
            OptionRow::text(key.clone(), value, |c| !c.is_control(), MAX_VALUE, empty)
        })
        .collect();
    OptionForm::new(t!("edit_title", name = id), rows)
        .with_hint(t!("edit_hint"))
        .showing_whole_values()
}

/// Only what is different from what the repository says. A new address where there was none
/// comments out the mirrors, which dnf would prefer to it, and that is shown like any change.
fn changes(edit: &EditRepo) -> Changes {
    let mut changed: Vec<(String, String)> = edit
        .old
        .iter()
        .enumerate()
        .filter(|(_, (key, _))| !locked(key, edit.apt.is_some()))
        .filter_map(|(row, (key, old))| {
            let new = edit.form.typed(row);
            (new != old).then(|| (key.clone(), new.to_owned()))
        })
        .collect();
    let had = |key: &str| edit.old.iter().any(|(k, v)| k == key && !v.is_empty());
    let new_address = !had(ADDRESS) && changed.iter().any(|(k, v)| k == ADDRESS && !v.is_empty());
    if new_address {
        for mirror in MIRRORS {
            if had(mirror) && !changed.iter().any(|(k, _)| k == mirror) {
                changed.push((mirror.to_owned(), String::new()));
            }
        }
    }
    Changes(changed)
}

/// Each change as it was and as it would be, to be read before saying yes.
fn before_and_after(old: &[(String, String)], new: &Changes) -> Vec<String> {
    new.0
        .iter()
        .map(|(key, will)| {
            let was = old
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .filter(|v| !v.is_empty())
                .map_or_else(|| t!("edit_empty").into_owned(), str::to_owned);
            let will = if will.is_empty() {
                t!("edit_commented_out").into_owned()
            } else {
                will.clone()
            };
            format!("{key}: {was} \u{2192} {will}")
        })
        .collect()
}

/// The act that makes the changes, once they are known to be writable.
fn reviewed(edit: &EditRepo, new: Changes) -> Result<Act, Refused> {
    let details = before_and_after(&edit.old, &new);
    match &edit.apt {
        Some(entry) => {
            let stanza = apt::format_of(&entry.file) == Some(true);
            apt::rewrite(&entry.block.text, stanza, &new)?;
            Ok(Act::AptEdit {
                file: entry.file.clone(),
                was: entry.block.text.clone(),
                changes: new,
                details,
            })
        }
        None => {
            new.check()?;
            Ok(Act::Edit {
                repo: edit.id.clone(),
                changes: new,
                details,
            })
        }
    }
}

fn reason(why: Refusal) -> String {
    match why {
        Refusal::Url => t!("bad_url"),
        Refusal::Suite => t!("bad_suite"),
        Refusal::Components => t!("bad_components"),
        Refusal::Key => t!("bad_field"),
        Refusal::Name | Refusal::Value => t!("bad_value"),
    }
    .into_owned()
}

impl PackagesPanel {
    /// Asks for what the repository under the cursor says, to edit it.
    pub(super) fn open_edit_repo(&mut self, id: String) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if !self.daemon.as_ref().is_some_and(super::add::is_dnf) {
            self.notice = Some((t!("edit_unsupported").into_owned(), false));
        } else if self.send(Request::Section(id.clone())) {
            self.stage = Stage::Reading(id);
        }
    }

    /// Shows what the apt repository under the cursor says, which is already read.
    pub(super) fn open_edit_apt(&mut self) {
        let Some(entry) = self.current_apt() else {
            return;
        };
        let mut old: Vec<(String, String)> = entry
            .block
            .section
            .entries
            .iter()
            .take(MAX_CHANGES)
            .map(|(key, value)| (clean(key, 40, false), clean(value, MAX_VALUE, false)))
            .collect();
        // Only a stanza can say it is switched off.
        let stanza = apt::format_of(&entry.file) == Some(true);
        if stanza && apt::value(&entry.block.section, "Enabled").is_none() {
            old.push(("Enabled".to_owned(), String::new()));
        }
        self.editing = Some(EditRepo {
            id: entry.file.clone(),
            form: form(&entry.file, &old, None, true),
            old,
            apt: Some(entry),
        });
    }

    pub(super) fn take_section(&mut self, id: &str, result: Result<Section, String>) {
        if !matches!(&self.stage, Stage::Reading(asked) if asked == id) {
            return;
        }
        self.stage = Stage::Idle;
        match result {
            Ok(section) => {
                let old = entries(&section);
                self.editing = Some(EditRepo {
                    id: id.to_owned(),
                    form: form(id, &old, section.commented_baseurl.as_deref(), false),
                    apt: None,
                    old,
                });
            }
            Err(reason) => {
                self.notice = Some((t!("failed", error = reason).into_owned(), false));
            }
        }
    }

    pub(super) fn type_in_edit(&mut self, code: KeyCode) {
        let Some(edit) = &mut self.editing else {
            return;
        };
        match edit.form.handle_key(code) {
            OptionOutcome::Cancelled => self.editing = None,
            OptionOutcome::Review => {
                let new = changes(edit);
                if new.is_empty() {
                    let row = edit.form.focus_row();
                    edit.form.refuse(row, t!("edit_nothing"));
                } else {
                    match reviewed(edit, new) {
                        Ok(act) => {
                            self.editing = None;
                            self.stage = Stage::Confirming(act, None);
                        }
                        Err(refused) => {
                            let row = edit
                                .old
                                .iter()
                                .position(|(k, _)| k.eq_ignore_ascii_case(&refused.key));
                            edit.form.refuse(row.unwrap_or(0), reason(refused.why));
                        }
                    }
                }
            }
            OptionOutcome::Open | OptionOutcome::Apply => {}
        }
    }
}

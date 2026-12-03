//! Editing a repository that is there: what it says is read (the files are readable by all), a
//! form changes it, and what would change is shown before and after. Only a `y` sends it to
//! `sysdeck-repod`, which asks for the password and changes only that repository's section.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::repository::{
    Refusal,
    edit::{Changes, Fields},
};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::{PackagesPanel, Stage};
use crate::{act::Act, job::Request};

const NAME: usize = 0;
const ADDRESS: usize = 1;
const SIGNED: usize = 2;

pub struct EditRepo {
    id: String,
    old: Fields,
    pub(crate) form: OptionForm,
}

fn form(id: &str, old: &Fields) -> OptionForm {
    let no_address = if old.mirrored {
        t!("edit_mirrored")
    } else {
        "".into()
    };
    let rows = vec![
        OptionRow::text(t!("add_name"), &old.name, |c| !c.is_control(), 200, ""),
        OptionRow::text(
            t!("add_url"),
            &old.baseurl,
            |c| c.is_ascii_graphic(),
            300,
            no_address,
        ),
        OptionRow::toggle(t!("add_signed"), old.signed_metadata),
    ];
    OptionForm::new(t!("edit_title", name = id), rows).with_hint(t!("edit_hint"))
}

/// Only what is different from what the repository says.
fn changes(edit: &EditRepo) -> Changes {
    let typed = |row: usize, old: &str| {
        let new = edit.form.typed(row);
        (new != old).then(|| new.to_owned())
    };
    Changes {
        name: typed(NAME, &edit.old.name),
        // Left empty, the address stays as it is.
        baseurl: typed(ADDRESS, &edit.old.baseurl).filter(|url| !url.is_empty()),
        signed_metadata: Some(edit.form.toggled(SIGNED))
            .filter(|on| *on != edit.old.signed_metadata),
    }
}

/// Each change as it was and as it would be, to be read before saying yes.
fn before_and_after(old: &Fields, new: &Changes) -> Vec<String> {
    let line = |label: &str, was: &str, will: &str| format!("{label}: {was} \u{2192} {will}");
    let yes_no = |on: bool| t!(if on { "yes" } else { "no" }).into_owned();
    let mut lines = vec![];
    if let Some(name) = &new.name {
        lines.push(line(&t!("add_name"), &old.name, name));
    }
    if let Some(url) = &new.baseurl {
        let was = if old.baseurl.is_empty() {
            t!("edit_mirrored").into_owned()
        } else {
            old.baseurl.clone()
        };
        lines.push(line(&t!("add_url"), &was, url));
        if old.mirrored {
            lines.push(t!("edit_mirrors_off").into_owned());
        }
    }
    if let Some(signed) = new.signed_metadata {
        lines.push(line(
            &t!("add_signed"),
            &yes_no(old.signed_metadata),
            &yes_no(signed),
        ));
    }
    lines
}

impl PackagesPanel {
    /// Asks for what the repository under the cursor says, to edit it.
    pub(super) fn open_edit_repo(&mut self, id: String) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
        } else if !self.daemon.as_ref().is_some_and(super::add::is_dnf) {
            self.notice = Some((t!("edit_unsupported").into_owned(), false));
        } else if self.send(Request::Fields(id.clone())) {
            self.stage = Stage::Reading(id);
        }
    }

    pub(super) fn take_fields(&mut self, id: &str, result: Result<Fields, String>) {
        if !matches!(&self.stage, Stage::Reading(asked) if asked == id) {
            return;
        }
        self.stage = Stage::Idle;
        match result {
            Ok(old) => {
                self.editing = Some(EditRepo {
                    id: id.to_owned(),
                    form: form(id, &old),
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
                    edit.form.refuse(NAME, t!("edit_nothing"));
                } else if let Err(refusal) = new.check() {
                    let (row, reason) = match refusal {
                        Refusal::Name => (NAME, t!("bad_repo_title")),
                        _ => (ADDRESS, t!("bad_url")),
                    };
                    edit.form.refuse(row, reason);
                } else {
                    let act = Act::Edit {
                        details: before_and_after(&edit.old, &new),
                        repo: edit.id.clone(),
                        changes: new,
                    };
                    self.editing = None;
                    self.stage = Stage::Confirming(act, None);
                }
            }
            OptionOutcome::Open | OptionOutcome::Apply => {}
        }
    }
}

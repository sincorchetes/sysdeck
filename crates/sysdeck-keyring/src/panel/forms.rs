//! The boxes where something is typed: the password of the vault, and an entry.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

mod entry;
mod export;
mod import;
mod password;

use entry::{EDIT_STRENGTH, NEW_STRENGTH, entry_rows, review_add, review_edit, strength};
use export::{STRENGTH_ROW, export_form, review_export};
use import::{
    heavy_form, password_form, path_form, preview_form, review_heavy,
    review_password as review_import_password, review_path, review_preview,
};
use password::{new_password, review_create, review_password};

use crate::{
    import::{Preview, Tried},
    job::Command,
    model::Item,
    secret::Secret,
};

/// Most characters a password or a secret takes in a box.
const MAX_SECRET: usize = 1024;
const MAX_NOTES: usize = 1024;

/// What can be added from the panel; the entries of NetworkManager are the service's.
const KINDS: [(&str, &str); 3] = [
    ("password", "kind_password"),
    ("secret", "kind_secret"),
    ("totp", "kind_totp"),
];

/// What a key did to a form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancelled,
    Send(Command),
}

fn is_text(c: char) -> bool {
    !c.is_control()
}

fn secret(label: String) -> OptionRow {
    OptionRow::secret(label, MAX_SECRET, t!("none"))
}

fn text(label: String, initial: &str, most: usize) -> OptionRow {
    OptionRow::text(label, initial, is_text, most, t!("none"))
}

pub enum Form {
    /// The first password, of a vault that is not there yet.
    Create(OptionForm),
    /// A new password for a vault that is open.
    Password(OptionForm),
    Unlock(OptionForm),
    /// The password of the login, for the vault to open with it too.
    LoginSlot(OptionForm),
    Add(OptionForm),
    /// Where to write the KDBX file, and its password.
    Export(OptionForm),
    /// The file to import.
    Import(OptionForm),
    /// What opens a protected file.
    ImportPassword {
        path: String,
        /// The user has been told the file is heavy and said to go on.
        confirmed: bool,
        form: OptionForm,
    },
    /// The file asks more of the machine than the usual profile: asks before it is read.
    ImportHeavy {
        path: String,
        form: OptionForm,
    },
    /// What is in the file, and what to do with what is there already.
    Preview {
        preview: Preview,
        form: OptionForm,
    },
    Edit {
        item: Item,
        form: OptionForm,
    },
}

impl Form {
    pub fn create() -> Self {
        Self::Create(new_password(t!("form_create_title"), true))
    }

    pub fn password() -> Self {
        Self::Password(new_password(t!("form_password_title"), false))
    }

    pub fn login_slot() -> Self {
        let rows = vec![secret(t!("form_login_password").into_owned())];
        let form = OptionForm::new(t!("form_login_title"), rows).with_hint(t!("form_login_hint"));
        Self::LoginSlot(form)
    }

    pub fn unlock() -> Self {
        let rows = vec![secret(t!("form_password").into_owned())];
        Self::Unlock(OptionForm::new(t!("form_unlock_title"), rows))
    }

    pub fn add() -> Self {
        let kinds = KINDS.iter().map(|(_, key)| t!(*key).into_owned()).collect();
        let mut rows = vec![OptionRow::choice(t!("form_kind"), kinds, 0)];
        rows.extend(entry_rows("", "", ""));
        let form = OptionForm::new(t!("form_add_title"), rows).with_hint(t!("form_add_hint"));
        Self::Add(form)
    }

    pub fn export() -> Self {
        Self::Export(export_form())
    }

    pub fn import() -> Self {
        Self::Import(path_form())
    }

    pub fn import_password(path: String, tried: Tried, confirmed: bool) -> Self {
        Self::ImportPassword {
            path,
            confirmed,
            form: password_form(tried),
        }
    }

    pub fn import_heavy(path: String, memory_mib: u64, lanes: u64) -> Self {
        Self::ImportHeavy {
            path,
            form: heavy_form(memory_mib, lanes),
        }
    }

    pub fn preview(preview: Preview) -> Self {
        let form = preview_form(&preview);
        Self::Preview { preview, form }
    }

    pub fn edit(item: Item) -> Self {
        let rows = entry_rows(&item.name, item.attribute("user"), item.attribute("url"));
        let title = t!("form_edit_title", name = &item.name);
        let form = OptionForm::new(title, rows).with_hint(t!("form_edit_hint"));
        Self::Edit { item, form }
    }

    fn form(&self) -> &OptionForm {
        match self {
            Self::Create(form)
            | Self::Password(form)
            | Self::Unlock(form)
            | Self::LoginSlot(form)
            | Self::Add(form)
            | Self::Export(form)
            | Self::Import(form)
            | Self::ImportPassword { form, .. }
            | Self::ImportHeavy { form, .. }
            | Self::Preview { form, .. }
            | Self::Edit { form, .. } => form,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::Create(form)
            | Self::Password(form)
            | Self::Unlock(form)
            | Self::LoginSlot(form)
            | Self::Add(form)
            | Self::Export(form)
            | Self::Import(form)
            | Self::ImportPassword { form, .. }
            | Self::ImportHeavy { form, .. }
            | Self::Preview { form, .. }
            | Self::Edit { form, .. } => form,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        self.form().draw(frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        let outcome = match self.form_mut().handle_key(code) {
            OptionOutcome::Cancelled => Outcome::Cancelled,
            OptionOutcome::Review => self.review(),
            OptionOutcome::Open | OptionOutcome::Apply => Outcome::Open,
        };
        self.show_strength();
        outcome
    }

    /// Under a new password, how strong it is. It only tells: the user decides.
    fn show_strength(&mut self) {
        match self {
            Self::Create(form) | Self::Password(form) => {
                let shown = sysdeck_strength::describe(form.typed(0), &[]);
                form.set_text(2, &shown);
            }
            Self::Export(form) => {
                let shown = sysdeck_strength::describe(form.typed(1), &[]);
                form.set_text(STRENGTH_ROW, &shown);
            }
            Self::Add(form) => {
                let own = [form.typed(1).to_owned(), form.typed(2).to_owned()];
                let shown = strength(form, 4, &own, form.chosen(0) == 0);
                form.set_text(NEW_STRENGTH, &shown);
            }
            Self::Edit { item, form } => {
                let shown = strength(
                    form,
                    3,
                    std::slice::from_ref(&item.name),
                    item.kind == "password",
                );
                form.set_text(EDIT_STRENGTH, &shown);
            }
            Self::Unlock(_)
            | Self::LoginSlot(_)
            | Self::Import(_)
            | Self::ImportPassword { .. }
            | Self::ImportHeavy { .. }
            | Self::Preview { .. } => {}
        }
    }

    fn review(&mut self) -> Outcome {
        match self {
            Self::Create(form) => review_create(form),
            Self::LoginSlot(form) => {
                Outcome::Send(Command::SetLoginSlot(Secret::new(form.typed(0))))
            }
            Self::Password(form) => review_password(form, Command::SetPassword),
            Self::Unlock(form) => Outcome::Send(Command::Unlock(Secret::new(form.typed(0)))),
            Self::Add(form) => review_add(form),
            Self::Export(form) => review_export(form),
            Self::Import(form) => review_path(form),
            Self::ImportPassword {
                path,
                confirmed,
                form,
            } => review_import_password(path, *confirmed, form),
            Self::ImportHeavy { path, form } => review_heavy(path, form),
            Self::Preview { preview, form } => review_preview(preview, form),
            Self::Edit { item, form } => review_edit(item, form),
        }
    }
}

#[cfg(test)]
mod tests;

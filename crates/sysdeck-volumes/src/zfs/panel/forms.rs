//! The boxes of the ZFS tab: names to type, the layout of a pool and the disks to give it.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::zfs::{Kind, Property, Request, names::MAX_NAME};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{candidates::Pinned, confirm::Confirm, zfs::model::Action};

mod build;

/// Most disks offered for a new pool.
pub const MAX_OFFERED: usize = sysdeck_core::zfs::MAX_DEVICES;

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-')
}

fn is_path(c: char) -> bool {
    is_name(c) || c == '/'
}

fn is_value(c: char) -> bool {
    !c.is_control()
}

pub enum Outcome {
    Open,
    Cancelled,
    Send(Action),
    Confirm(Confirm<Action>),
}

pub enum Form {
    NewPool {
        form: OptionForm,
        candidates: Vec<Pinned>,
    },
    NewDataset {
        form: OptionForm,
        parent: String,
    },
    Snapshot {
        form: OptionForm,
        dataset: String,
        guid: String,
    },
    Property {
        form: OptionForm,
        dataset: String,
        guid: String,
    },
    LoadKey {
        form: OptionForm,
        name: String,
        guid: String,
    },
}

/// A passphrase, shown as stars.
fn secret(label: impl Into<String>) -> OptionRow {
    OptionRow::secret(label, sysdeck_core::zfs::secret::MAX, t!("none"))
}

fn text(label: String, filter: fn(char) -> bool) -> OptionRow {
    OptionRow::text(label, "", filter, MAX_NAME, t!("none"))
}

impl Form {
    pub fn new_pool(mut candidates: Vec<(Pinned, String)>) -> Self {
        candidates.truncate(MAX_OFFERED);
        let layouts = Kind::ALL.iter().map(|k| k.word().to_owned()).collect();
        let mut rows = vec![
            text(t!("zfs_form_pool_name").into_owned(), is_name),
            OptionRow::choice(t!("zfs_form_layout"), layouts, 0),
        ];
        rows.extend(
            candidates
                .iter()
                .map(|(_, label)| OptionRow::toggle(label.clone(), false)),
        );
        Self::NewPool {
            form: OptionForm::new(t!("zfs_form_new_pool"), rows).with_hint(t!("form_choose_hint")),
            candidates: candidates.into_iter().map(|(pin, _)| pin).collect(),
        }
    }

    pub fn new_dataset(parent: &str) -> Self {
        let rows = vec![
            text(t!("zfs_form_dataset_name").into_owned(), is_path),
            OptionRow::toggle(t!("zfs_form_encrypted"), false),
            secret(t!("zfs_form_passphrase")),
            secret(t!("zfs_form_repeat")),
        ];
        Self::NewDataset {
            form: OptionForm::new(t!("zfs_form_new_dataset", parent = parent), rows)
                .with_hint(t!("zfs_form_hint")),
            parent: parent.to_owned(),
        }
    }

    /// The passphrase of a dataset whose key is not loaded.
    pub fn load_key(name: &str, guid: &str) -> Self {
        Self::LoadKey {
            form: OptionForm::new(
                t!("zfs_form_load_key", of = name),
                vec![secret(t!("zfs_form_passphrase"))],
            )
            .with_hint(t!("zfs_form_hint")),
            name: name.to_owned(),
            guid: guid.to_owned(),
        }
    }

    pub fn snapshot(dataset: &str, guid: &str) -> Self {
        let row = text(t!("zfs_form_label").into_owned(), is_name);
        Self::Snapshot {
            form: OptionForm::new(t!("zfs_form_new_snapshot", of = dataset), vec![row])
                .with_hint(t!("zfs_form_hint")),
            dataset: dataset.to_owned(),
            guid: guid.to_owned(),
        }
    }

    pub fn property(dataset: &str, guid: &str) -> Self {
        let words = Property::ALL.iter().map(|p| p.word().to_owned()).collect();
        let rows = vec![
            OptionRow::choice(t!("zfs_form_property"), words, 0),
            OptionRow::text(t!("zfs_form_value"), "", is_value, MAX_NAME, t!("none")),
        ];
        Self::Property {
            form: OptionForm::new(t!("zfs_form_set_property", of = dataset), rows)
                .with_hint(t!("zfs_form_hint")),
            dataset: dataset.to_owned(),
            guid: guid.to_owned(),
        }
    }

    fn form(&self) -> &OptionForm {
        match self {
            Self::NewPool { form, .. }
            | Self::NewDataset { form, .. }
            | Self::Snapshot { form, .. }
            | Self::Property { form, .. }
            | Self::LoadKey { form, .. } => form,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::NewPool { form, .. }
            | Self::NewDataset { form, .. }
            | Self::Snapshot { form, .. }
            | Self::Property { form, .. }
            | Self::LoadKey { form, .. } => form,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        self.form().draw(frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        match self.form_mut().handle_key(code) {
            OptionOutcome::Cancelled => Outcome::Cancelled,
            OptionOutcome::Review => self.review(),
            OptionOutcome::Open | OptionOutcome::Apply => Outcome::Open,
        }
    }

    fn review(&mut self) -> Outcome {
        match self {
            Self::NewPool { form, candidates } => build::new_pool(form, candidates),
            Self::NewDataset { form, parent } => build::new_dataset(form, parent),
            Self::Snapshot {
                form,
                dataset,
                guid,
            } => build::snapshot(form, dataset, guid),
            Self::Property {
                form,
                dataset,
                guid,
            } => build::property(form, dataset, guid),
            Self::LoadKey { form, name, guid } => build::load_key(form, name, guid),
        }
    }
}

/// What is typed in a box becomes a request, or the box says what is wrong.
fn made(form: &mut OptionForm, row: usize, fields: &[&str], part: String) -> Option<Request> {
    let request = Request::from_fields(fields).ok();
    if request.is_none() {
        form.refuse(row, part);
    }
    request
}

#[cfg(test)]
mod tests;

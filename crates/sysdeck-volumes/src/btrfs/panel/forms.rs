//! The boxes of the Btrfs tab: labels and places to type, and the devices to choose.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use review::{place, review_new};
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{
    btrfs::storage::{
        Action, DATA_LEVELS, FsGuard, METADATA_LEVELS, SubvolumePin,
        guard::{MAX_LABEL, MAX_PATH, is_label},
    },
    candidates::Pinned,
    confirm::Confirm,
};

mod review;

/// Most devices offered for a new filesystem.
pub const MAX_OFFERED: usize = 16;

fn is_text(c: char) -> bool {
    !c.is_control()
}

fn is_path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | '+' | '-' | '/')
}

pub enum Outcome {
    Open,
    Cancelled,
    Send(Action),
    Confirm(Confirm<Action>),
}

pub enum Form {
    NewFilesystem {
        form: OptionForm,
        candidates: Vec<(Pinned, String)>,
    },
    AddDevice {
        form: OptionForm,
        fs: String,
        guard: FsGuard,
        candidates: Vec<Pinned>,
    },
    RemoveDevice {
        form: OptionForm,
        fs: String,
        guard: FsGuard,
        blocks: Vec<String>,
    },
    NewSubvolume {
        form: OptionForm,
        fs: String,
        guard: FsGuard,
    },
    Snapshot {
        form: OptionForm,
        fs: String,
        guard: FsGuard,
        source: SubvolumePin,
    },
    Label {
        form: OptionForm,
        fs: String,
        guard: FsGuard,
    },
}

fn levels(list: &[(&str, usize)]) -> Vec<String> {
    list.iter().map(|(level, _)| (*level).to_owned()).collect()
}

fn path_row(label: String) -> OptionRow {
    OptionRow::text(label, "", is_path_char, MAX_PATH, t!("none"))
}

impl Form {
    pub fn new_filesystem(mut candidates: Vec<(Pinned, String)>) -> Self {
        candidates.truncate(MAX_OFFERED);
        let mut rows = vec![
            OptionRow::text(t!("form_label"), "", is_text, MAX_LABEL, t!("none")),
            OptionRow::choice(t!("form_data_level"), levels(&DATA_LEVELS), 0),
            OptionRow::choice(t!("form_metadata_level"), levels(&METADATA_LEVELS), 0),
        ];
        rows.extend(
            candidates
                .iter()
                .map(|(_, label)| OptionRow::toggle(label.clone(), false)),
        );
        Self::NewFilesystem {
            form: OptionForm::new(t!("form_new_fs"), rows).with_hint(t!("form_choose_hint")),
            candidates,
        }
    }

    pub fn add_device(fs: &str, guard: FsGuard, candidates: Vec<(Pinned, String)>) -> Self {
        let labels = candidates.iter().map(|(_, label)| label.clone()).collect();
        Self::AddDevice {
            form: OptionForm::new(
                t!("btrfs_form_add_device"),
                vec![OptionRow::choice(t!("form_device"), labels, 0)],
            ),
            fs: fs.to_owned(),
            guard,
            candidates: candidates.into_iter().map(|(pin, _)| pin).collect(),
        }
    }

    pub fn remove_device(fs: &str, guard: FsGuard, members: Vec<(String, String)>) -> Self {
        let labels = members.iter().map(|(_, label)| label.clone()).collect();
        Self::RemoveDevice {
            form: OptionForm::new(
                t!("form_remove_device"),
                vec![OptionRow::choice(t!("form_device"), labels, 0)],
            ),
            fs: fs.to_owned(),
            guard,
            blocks: members.into_iter().map(|(block, _)| block).collect(),
        }
    }

    pub fn new_subvolume(fs: &str, guard: FsGuard) -> Self {
        Self::NewSubvolume {
            form: OptionForm::new(
                t!("form_new_subvolume"),
                vec![path_row(t!("form_place").into_owned())],
            )
            .with_hint(t!("form_place_hint")),
            fs: fs.to_owned(),
            guard,
        }
    }

    pub fn snapshot(fs: &str, guard: FsGuard, source: SubvolumePin) -> Self {
        let rows = vec![
            path_row(t!("form_place").into_owned()),
            OptionRow::toggle(t!("form_read_only"), true),
        ];
        let title = t!("btrfs_form_snapshot", of = &source.path);
        Self::Snapshot {
            form: OptionForm::new(title, rows).with_hint(t!("form_place_hint")),
            fs: fs.to_owned(),
            guard,
            source,
        }
    }

    pub fn label(fs: &str, guard: FsGuard, now: &str) -> Self {
        let row = OptionRow::text(t!("form_label"), now, is_text, MAX_LABEL, t!("none"));
        Self::Label {
            form: OptionForm::new(t!("form_set_label"), vec![row]),
            fs: fs.to_owned(),
            guard,
        }
    }

    fn form(&self) -> &OptionForm {
        match self {
            Self::NewFilesystem { form, .. }
            | Self::AddDevice { form, .. }
            | Self::RemoveDevice { form, .. }
            | Self::NewSubvolume { form, .. }
            | Self::Snapshot { form, .. }
            | Self::Label { form, .. } => form,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::NewFilesystem { form, .. }
            | Self::AddDevice { form, .. }
            | Self::RemoveDevice { form, .. }
            | Self::NewSubvolume { form, .. }
            | Self::Snapshot { form, .. }
            | Self::Label { form, .. } => form,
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
            Self::NewFilesystem { form, candidates } => review_new(form, candidates),
            Self::AddDevice {
                form,
                fs,
                guard,
                candidates,
            } => match candidates.get(form.chosen(0)) {
                Some(member) => Outcome::Send(Action::AddDevice {
                    fs: fs.clone(),
                    guard: guard.clone(),
                    member: member.clone(),
                }),
                None => Outcome::Cancelled,
            },
            Self::RemoveDevice {
                form,
                fs,
                guard,
                blocks,
            } => match blocks.get(form.chosen(0)) {
                Some(block) => Outcome::Send(Action::RemoveDevice {
                    fs: fs.clone(),
                    guard: guard.clone(),
                    block: block.clone(),
                }),
                None => Outcome::Cancelled,
            },
            Self::NewSubvolume { form, fs, guard } => match place(form, 0) {
                Some(name) => Outcome::Send(Action::CreateSubvolume {
                    fs: fs.clone(),
                    guard: guard.clone(),
                    name,
                }),
                None => Outcome::Open,
            },
            Self::Snapshot {
                form,
                fs,
                guard,
                source,
            } => match place(form, 0) {
                Some(dest) => Outcome::Send(Action::Snapshot {
                    fs: fs.clone(),
                    guard: guard.clone(),
                    source: source.clone(),
                    dest,
                    read_only: form.toggled(1),
                }),
                None => Outcome::Open,
            },
            Self::Label { form, fs, guard } => {
                let label = form.typed(0).to_owned();
                if is_label(&label) {
                    Outcome::Send(Action::SetLabel {
                        fs: fs.clone(),
                        guard: guard.clone(),
                        label,
                    })
                } else {
                    form.refuse(0, t!("form_bad_label"));
                    Outcome::Open
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

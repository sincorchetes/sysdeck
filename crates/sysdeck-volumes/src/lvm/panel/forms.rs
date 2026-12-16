//! The boxes of the LVM tab: names and sizes to type, and the free devices to choose.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{
    candidates::Pinned,
    confirm::Confirm,
    format::{parse_size, size},
    lvm::storage::{
        Action, VolumeGuard,
        guard::{MAX_NAME, is_name},
    },
};

/// Most devices offered for a new group.
pub const MAX_OFFERED: usize = 16;

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-')
}

fn is_size_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

const SIZE_CHARS: usize = 16;

pub enum Outcome {
    Open,
    Cancelled,
    Send(Action),
    Confirm(Confirm<Action>),
}

pub enum Form {
    NewGroup {
        form: OptionForm,
        candidates: Vec<(Pinned, String)>,
    },
    AddDevice {
        form: OptionForm,
        group: String,
        candidates: Vec<Pinned>,
    },
    NewVolume {
        form: OptionForm,
        group: String,
        free: u64,
    },
    Grow {
        form: OptionForm,
        volume: String,
        guard: VolumeGuard,
        filesystem: Option<String>,
        most: u64,
    },
    Snapshot {
        form: OptionForm,
        volume: String,
        free: u64,
    },
}

fn name_row() -> OptionRow {
    OptionRow::text(t!("form_name"), "", is_name_char, MAX_NAME, t!("none"))
}

fn size_row(label: String, start: &str) -> OptionRow {
    OptionRow::text(label, start, is_size_char, SIZE_CHARS, t!("none"))
}

impl Form {
    pub fn new_group(mut candidates: Vec<(Pinned, String)>) -> Self {
        candidates.truncate(MAX_OFFERED);
        let mut rows = vec![name_row()];
        rows.extend(
            candidates
                .iter()
                .map(|(_, label)| OptionRow::toggle(label.clone(), false)),
        );
        Self::NewGroup {
            form: OptionForm::new(t!("form_new_group"), rows).with_hint(t!("form_choose_hint")),
            candidates,
        }
    }

    pub fn add_device(group: &str, candidates: Vec<(Pinned, String)>) -> Self {
        let labels = candidates.iter().map(|(_, label)| label.clone()).collect();
        Self::AddDevice {
            form: OptionForm::new(
                t!("form_add_device"),
                vec![OptionRow::choice(t!("form_device"), labels, 0)],
            ),
            group: group.to_owned(),
            candidates: candidates.into_iter().map(|(pin, _)| pin).collect(),
        }
    }

    pub fn new_volume(group: &str, free: u64) -> Self {
        let rows = vec![name_row(), size_row(t!("form_size").into_owned(), "")];
        let title = t!("form_new_volume", free = size(free));
        Self::NewVolume {
            form: OptionForm::new(title, rows).with_hint(t!("form_size_hint")),
            group: group.to_owned(),
            free,
        }
    }

    pub fn grow(
        volume: &str,
        guard: VolumeGuard,
        filesystem: Option<String>,
        now: u64,
        free: u64,
    ) -> Self {
        let title = t!("form_grow", now = size(now), free = size(free));
        Self::Grow {
            form: OptionForm::new(title, vec![size_row(t!("form_new_size").into_owned(), "")])
                .with_hint(t!("form_size_hint")),
            volume: volume.to_owned(),
            guard,
            filesystem,
            most: now.saturating_add(free),
        }
    }

    pub fn snapshot(volume: &str, free: u64) -> Self {
        let rows = vec![name_row(), size_row(t!("form_size").into_owned(), "")];
        let title = t!("form_snapshot", free = size(free));
        Self::Snapshot {
            form: OptionForm::new(title, rows).with_hint(t!("form_size_hint")),
            volume: volume.to_owned(),
            free,
        }
    }

    fn form(&self) -> &OptionForm {
        match self {
            Self::NewGroup { form, .. }
            | Self::AddDevice { form, .. }
            | Self::NewVolume { form, .. }
            | Self::Grow { form, .. }
            | Self::Snapshot { form, .. } => form,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::NewGroup { form, .. }
            | Self::AddDevice { form, .. }
            | Self::NewVolume { form, .. }
            | Self::Grow { form, .. }
            | Self::Snapshot { form, .. } => form,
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
            Self::NewGroup { form, candidates } => review_group(form, candidates),
            Self::AddDevice {
                form,
                group,
                candidates,
            } => match candidates.get(form.chosen(0)) {
                Some(member) => Outcome::Send(Action::AddDevice {
                    group: group.clone(),
                    member: member.clone(),
                }),
                None => Outcome::Cancelled,
            },
            Self::NewVolume { form, group, free } => match name_and_size(form, *free) {
                Some((name, size)) => Outcome::Send(Action::CreateVolume {
                    group: group.clone(),
                    name,
                    size,
                }),
                None => Outcome::Open,
            },
            Self::Grow {
                form,
                volume,
                guard,
                filesystem,
                most,
            } => match parse_size(form.typed(0), *most) {
                Some(new_size) => Outcome::Send(Action::GrowVolume {
                    volume: volume.clone(),
                    new_size,
                    filesystem: filesystem.clone(),
                    guard: guard.clone(),
                }),
                None => {
                    form.refuse(0, t!("form_bad_size"));
                    Outcome::Open
                }
            },
            Self::Snapshot { form, volume, free } => match name_and_size(form, *free) {
                Some((name, size)) => Outcome::Send(Action::Snapshot {
                    volume: volume.clone(),
                    name,
                    size,
                }),
                None => Outcome::Open,
            },
        }
    }
}

/// The name (row 0) and the size (row 1) the form has, or nothing, with what is wrong said on
/// its row.
fn name_and_size(form: &mut OptionForm, most: u64) -> Option<(String, u64)> {
    let name = form.typed(0).to_owned();
    if !is_name(&name) {
        form.refuse(0, t!("lvm_bad_name"));
        return None;
    }
    let bytes = parse_size(form.typed(1), most);
    if bytes.is_none() {
        form.refuse(1, t!("form_bad_size"));
    }
    bytes.map(|bytes| (name, bytes))
}

fn review_group(form: &mut OptionForm, candidates: &[(Pinned, String)]) -> Outcome {
    let name = form.typed(0).to_owned();
    if !is_name(&name) {
        form.refuse(0, t!("lvm_bad_name"));
        return Outcome::Open;
    }
    let members: Vec<Pinned> = candidates
        .iter()
        .enumerate()
        .filter(|(at, _)| form.toggled(1 + at))
        .map(|(_, (pin, _))| pin.clone())
        .collect();
    if members.is_empty() {
        form.refuse(1, t!("lvm_form_few"));
        return Outcome::Open;
    }
    let devices: Vec<&str> = members.iter().map(|m| m.device.as_str()).collect();
    let question = t!(
        "confirm_new_group",
        name = &name,
        devices = devices.join(", ")
    );
    let action = Action::CreateGroup {
        name: name.clone(),
        members,
    };
    Outcome::Confirm(Confirm::typed(name, action, &question))
}

#[cfg(test)]
mod tests;

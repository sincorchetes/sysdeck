//! The boxes of the tab: a choice, the devices of a new array, and the questions that ask
//! for the name of what is to be destroyed.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome, OptionForm, OptionOutcome, OptionRow};

use crate::{
    format::size,
    raid::{
        bus::{MAX_NAME, is_name},
        storage::{Action, LEVELS, Pinned, SyncAction, fewest},
    },
};

/// Most devices offered for a new array.
pub const MAX_OFFERED: usize = 16;

const CHUNKS: [(u32, &str); 6] = [
    (0, "default"),
    (64, "64 KiB"),
    (128, "128 KiB"),
    (256, "256 KiB"),
    (512, "512 KiB"),
    (1024, "1 MiB"),
];

const SYNCS: [SyncAction; 3] = [SyncAction::Check, SyncAction::Repair, SyncAction::Idle];

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')
}

/// A device on offer, as the user reads it.
pub fn describe(device: &str, bytes: u64, what: &str) -> String {
    if what.is_empty() {
        format!("{device} ({})", size(bytes))
    } else {
        format!("{device} ({}, {what}: erased)", size(bytes))
    }
}

pub enum Outcome {
    Open,
    Cancelled,
    Send(Action),
    Confirm(Confirm),
}

pub enum Form {
    Sync {
        form: OptionForm,
        array: String,
    },
    Add {
        form: OptionForm,
        array: String,
        candidates: Vec<Pinned>,
    },
    Remove {
        form: OptionForm,
        array: String,
        blocks: Vec<String>,
    },
    New {
        form: OptionForm,
        candidates: Vec<(Pinned, String)>,
    },
}

impl Form {
    pub fn sync(array: &str) -> Self {
        let words = vec![t!("sync_check"), t!("sync_repair"), t!("sync_idle")]
            .into_iter()
            .map(Into::into)
            .collect();
        Self::Sync {
            form: OptionForm::new(
                t!("form_sync"),
                vec![OptionRow::choice(t!("form_action"), words, 0)],
            ),
            array: array.to_owned(),
        }
    }

    pub fn add(array: &str, candidates: Vec<(Pinned, String)>) -> Self {
        let labels = candidates.iter().map(|(_, label)| label.clone()).collect();
        Self::Add {
            form: OptionForm::new(
                t!("form_add"),
                vec![OptionRow::choice(t!("form_device"), labels, 0)],
            ),
            array: array.to_owned(),
            candidates: candidates.into_iter().map(|(pin, _)| pin).collect(),
        }
    }

    pub fn remove(array: &str, members: Vec<(String, String)>) -> Self {
        let labels = members.iter().map(|(_, label)| label.clone()).collect();
        Self::Remove {
            form: OptionForm::new(
                t!("form_remove"),
                vec![OptionRow::choice(t!("form_device"), labels, 0)],
            ),
            array: array.to_owned(),
            blocks: members.into_iter().map(|(block, _)| block).collect(),
        }
    }

    pub fn new_array(mut candidates: Vec<(Pinned, String)>) -> Self {
        candidates.truncate(MAX_OFFERED);
        let levels = LEVELS
            .iter()
            .map(|(level, _)| (*level).to_owned())
            .collect();
        let chunks = CHUNKS
            .iter()
            .map(|(_, label)| (*label).to_owned())
            .collect();
        let mut rows = vec![
            OptionRow::choice(t!("form_level"), levels, 0),
            OptionRow::text(t!("form_name"), "", is_name_char, MAX_NAME, t!("none")),
            OptionRow::choice(t!("form_chunk"), chunks, 0),
        ];
        rows.extend(
            candidates
                .iter()
                .map(|(_, label)| OptionRow::toggle(label.clone(), false)),
        );
        Self::New {
            form: OptionForm::new(t!("form_new"), rows).with_hint(t!("form_new_hint")),
            candidates,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::Sync { form, .. }
            | Self::Add { form, .. }
            | Self::Remove { form, .. }
            | Self::New { form, .. } => form,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        match self {
            Self::Sync { form, .. }
            | Self::Add { form, .. }
            | Self::Remove { form, .. }
            | Self::New { form, .. } => form.draw(frame, area),
        }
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
            Self::Sync { form, array } => Outcome::Send(Action::Sync {
                array: array.clone(),
                action: SYNCS
                    .get(form.chosen(0))
                    .copied()
                    .unwrap_or(SyncAction::Check),
            }),
            Self::Add {
                form,
                array,
                candidates,
            } => match candidates.get(form.chosen(0)) {
                Some(member) => Outcome::Send(Action::AddMember {
                    array: array.clone(),
                    member: member.clone(),
                }),
                None => Outcome::Cancelled,
            },
            Self::Remove {
                form,
                array,
                blocks,
            } => match blocks.get(form.chosen(0)) {
                Some(block) => Outcome::Send(Action::RemoveMember {
                    array: array.clone(),
                    block: block.clone(),
                }),
                None => Outcome::Cancelled,
            },
            Self::New { form, candidates } => review_new(form, candidates),
        }
    }
}

fn review_new(form: &mut OptionForm, candidates: &[(Pinned, String)]) -> Outcome {
    let level = LEVELS
        .get(form.chosen(0))
        .map_or("raid1", |(level, _)| *level);
    let name = form.typed(1).to_owned();
    if !is_name(&name) {
        form.refuse(1, t!("form_bad_name"));
        return Outcome::Open;
    }
    let members: Vec<Pinned> = candidates
        .iter()
        .enumerate()
        .filter(|(at, _)| form.toggled(3 + at))
        .map(|(_, (pin, _))| pin.clone())
        .collect();
    let needed = fewest(level).unwrap_or(2);
    if members.len() < needed {
        form.refuse(3, t!("form_few", level = level, count = needed));
        return Outcome::Open;
    }
    let chunk_kib = if level == "raid1" {
        0
    } else {
        CHUNKS.get(form.chosen(2)).map_or(0, |(kib, _)| *kib)
    };
    let devices: Vec<&str> = members.iter().map(|m| m.device.as_str()).collect();
    let question = t!("confirm_new", name = &name, devices = devices.join(", "));
    let action = Action::Create {
        level: level.to_owned(),
        name: name.clone(),
        chunk_kib,
        members,
    };
    Outcome::Confirm(Confirm::typed(name, action, &question))
}

/// A question to answer before a change is made.
pub enum Confirm {
    /// A yes or no, drawn in the line below.
    Stop { array: String, name: String },
    /// The name of what is to be destroyed, typed.
    Typed {
        expected: String,
        action: Action,
        form: LineForm,
    },
}

pub enum Answer {
    Open,
    Cancelled,
    Send(Action),
    /// What was typed is not what was asked for.
    Wrong,
}

impl Confirm {
    pub fn typed(expected: String, action: Action, question: &str) -> Self {
        let form = LineForm::new(t!("confirm_title"), question.to_owned());
        Self::Typed {
            expected,
            action,
            form,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        if let Self::Typed { form, .. } = self {
            form.draw(frame, area);
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Answer {
        match self {
            Self::Stop { array, .. } => {
                if code == KeyCode::Char('y') {
                    Answer::Send(Action::Stop {
                        array: array.clone(),
                    })
                } else {
                    Answer::Cancelled
                }
            }
            Self::Typed {
                expected,
                action,
                form,
            } => match form.handle_key(code) {
                LineOutcome::Open => Answer::Open,
                LineOutcome::Cancelled => Answer::Cancelled,
                LineOutcome::Submit(text) if text.trim() == expected => {
                    Answer::Send(action.clone())
                }
                LineOutcome::Submit(_) => Answer::Wrong,
            },
        }
    }
}

#[cfg(test)]
mod tests;

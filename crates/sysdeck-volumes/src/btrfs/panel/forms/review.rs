//! Checking what was typed in the boxes before it becomes a command.

use rust_i18n::t;
use sysdeck_panel::OptionForm;

use super::Outcome;
use crate::{
    btrfs::storage::{
        Action, DATA_LEVELS, METADATA_LEVELS, fewest,
        guard::{is_label, is_subvolume_path},
    },
    candidates::Pinned,
    confirm::Confirm,
};

/// The place typed in `row`, or nothing with what is wrong said on the row.
pub(super) fn place(form: &mut OptionForm, row: usize) -> Option<String> {
    let text = form.typed(row).to_owned();
    if is_subvolume_path(&text) {
        Some(text)
    } else {
        form.refuse(row, t!("form_bad_place"));
        None
    }
}

pub(super) fn review_new(form: &mut OptionForm, candidates: &[(Pinned, String)]) -> Outcome {
    let label = form.typed(0).to_owned();
    if !is_label(&label) {
        form.refuse(0, t!("form_bad_label"));
        return Outcome::Open;
    }
    let data = DATA_LEVELS
        .get(form.chosen(1))
        .map_or("single", |(level, _)| *level);
    let metadata = METADATA_LEVELS
        .get(form.chosen(2))
        .map_or("dup", |(level, _)| *level);
    let members: Vec<Pinned> = candidates
        .iter()
        .enumerate()
        .filter(|(at, _)| form.toggled(3 + at))
        .map(|(_, (pin, _))| pin.clone())
        .collect();
    let needed = fewest(&DATA_LEVELS, data)
        .unwrap_or(1)
        .max(fewest(&METADATA_LEVELS, metadata).unwrap_or(1));
    if members.len() < needed {
        form.refuse(3, t!("form_few", count = needed));
        return Outcome::Open;
    }
    let devices: Vec<&str> = members.iter().map(|m| m.device.as_str()).collect();
    let question = t!(
        "confirm_new_fs",
        name = &label,
        devices = devices.join(", ")
    );
    let action = Action::CreateFilesystem {
        label: label.clone(),
        data: data.to_owned(),
        metadata: metadata.to_owned(),
        members,
    };
    Outcome::Confirm(Confirm::typed(label, action, &question))
}

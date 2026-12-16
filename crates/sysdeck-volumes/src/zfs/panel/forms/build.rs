//! Turning what was typed in a box into the request it asks for.

use rust_i18n::t;
use sysdeck_core::zfs::{Kind, Property, names::is_pool};
use sysdeck_panel::OptionForm;

use super::{Outcome, made};
use crate::{candidates::Pinned, confirm::Confirm, zfs::model::Action};

fn send(request: Option<sysdeck_core::zfs::Request>) -> Outcome {
    request.map_or(Outcome::Open, |request| Outcome::Send(Action::Run(request)))
}

pub fn new_pool(form: &mut OptionForm, candidates: &[Pinned]) -> Outcome {
    let name = form.typed(0).to_owned();
    let kind = Kind::ALL.get(form.chosen(1)).map_or("stripe", |k| k.word());
    let devices: Vec<&str> = candidates
        .iter()
        .enumerate()
        .filter(|(at, _)| form.toggled(2 + at))
        .map(|(_, pin)| pin.device.as_str())
        .collect();
    let mut fields = vec!["create-pool", name.as_str(), kind];
    fields.extend(&devices);
    // What is wrong is said on the name, or on the first disk when the name is a good one.
    let row = if is_pool(&name) { 2 } else { 0 };
    let Some(request) = made(form, row, &fields, t!("zfs_form_bad_pool").into_owned()) else {
        return Outcome::Open;
    };
    let question = t!(
        "zfs_confirm_new_pool",
        name = &name,
        devices = devices.join(", ")
    );
    Outcome::Confirm(Confirm::typed(name, Action::Run(request), &question))
}

pub fn new_dataset(form: &mut OptionForm, parent: &str) -> Outcome {
    let full = format!("{parent}/{}", form.typed(0));
    send(made(
        form,
        0,
        &["create-dataset", &full],
        t!("zfs_form_bad_name").into_owned(),
    ))
}

pub fn snapshot(form: &mut OptionForm, dataset: &str, guid: &str) -> Outcome {
    let label = form.typed(0).to_owned();
    send(made(
        form,
        0,
        &["snapshot", dataset, guid, &label],
        t!("zfs_form_bad_name").into_owned(),
    ))
}

pub fn property(form: &mut OptionForm, dataset: &str, guid: &str) -> Outcome {
    let word = Property::ALL
        .get(form.chosen(0))
        .map_or("compression", |p| p.word());
    let value = form.typed(1).to_owned();
    send(made(
        form,
        1,
        &["set", dataset, guid, word, &value],
        t!("zfs_form_bad_value").into_owned(),
    ))
}

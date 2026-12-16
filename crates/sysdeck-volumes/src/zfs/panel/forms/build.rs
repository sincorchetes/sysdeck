//! Turning what was typed in a box into the request it asks for.

use rust_i18n::t;
use sysdeck_core::zfs::{Kind, Passphrase, Property, names::is_pool};
use sysdeck_panel::OptionForm;
use zeroize::Zeroizing;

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
    if !form.toggled(1) {
        let bad = t!("zfs_form_bad_name").into_owned();
        return send(made(form, 0, &["create-dataset", &full], bad));
    }
    let Some(secret) = typed_twice(form, 2, 3) else {
        return Outcome::Open;
    };
    let bad = t!("zfs_form_bad_name").into_owned();
    send(made(
        form,
        0,
        &["create-encrypted", &full, secret.as_str()],
        bad,
    ))
}

pub fn load_key(form: &mut OptionForm, name: &str, guid: &str) -> Outcome {
    let secret = Zeroizing::new(form.typed(0).to_owned());
    let bad = t!("zfs_form_bad_passphrase").into_owned();
    send(made(
        form,
        0,
        &["load-key", name, guid, secret.as_str()],
        bad,
    ))
}

/// The passphrase typed in `first`, if `again` has the same: the box says what is wrong if not.
fn typed_twice(form: &mut OptionForm, first: usize, again: usize) -> Option<Zeroizing<String>> {
    let secret = Zeroizing::new(form.typed(first).to_owned());
    if Passphrase::new(&secret).is_none() {
        form.refuse(first, t!("zfs_form_bad_passphrase").into_owned());
        return None;
    }
    if *secret != form.typed(again) {
        form.refuse(again, t!("zfs_form_not_the_same").into_owned());
        return None;
    }
    Some(secret)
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

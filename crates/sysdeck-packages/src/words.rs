//! A change, in the user's words.

use rust_i18n::t;
use sysdeck_packagekit::{Change, PackageId};

/// The package a change is about: the panel changes one at a time.
fn named(change: &Change) -> (&str, &str) {
    change
        .ids()
        .first()
        .map_or(("", ""), |id: &PackageId| (id.name(), id.version()))
}

/// The title of the box that asks, and the question in it.
pub fn question(change: &Change) -> (String, String) {
    let (name, version) = named(change);
    let (title, question) = match change {
        Change::Remove(_) => (
            t!("remove_title"),
            t!("remove_question", name = name, version = version),
        ),
        Change::Replace(_) => (
            t!("replace_title"),
            t!("replace_question", name = name, version = version),
        ),
        Change::Install(_) | Change::Update(_) => (
            t!("install_title"),
            t!("install_question", name = name, version = version),
        ),
    };
    (title.into_owned(), question.into_owned())
}

pub fn doing(change: &Change) -> String {
    let (name, _) = named(change);
    match change {
        Change::Remove(_) => t!("removing", name = name),
        Change::Replace(_) => t!("replacing", name = name),
        Change::Install(_) | Change::Update(_) => t!("installing", name = name),
    }
    .into_owned()
}

pub fn done(change: &Change) -> String {
    let (name, _) = named(change);
    match change {
        Change::Remove(_) => t!("removed", name = name),
        Change::Replace(_) => t!("replaced", name = name),
        Change::Install(_) | Change::Update(_) => t!("installed_done", name = name),
    }
    .into_owned()
}

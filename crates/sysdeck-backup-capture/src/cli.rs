//! The four options that the programs of this crate share (`sysdeck-backup-capture`,
//! `-maintain` and `-restorer`): where the repository, its key, its pin and the record of the
//! recovery key are. Each program has its own table and adds its own options; the four and what is
//! made of them are here, once. The units give none of them: they are for a trial on a machine of
//! its own.

use std::path::PathBuf;

use sysdeck_cli::{Opt, Parsed};

use crate::Paths;

pub const REPOSITORY: Opt<'static> = Opt {
    long: "repository",
    short: None,
    value: Some("FILE"),
    help: "The file with the folder of the repository.",
};

pub const KEY: Opt<'static> = Opt {
    long: "key",
    short: None,
    value: Some("FILE"),
    help: "The key of the repository (by default the credential repokey of the unit).",
};

pub const PIN: Opt<'static> = Opt {
    long: "pin",
    short: None,
    value: Some("FILE"),
    help: "The id of the repository that may be written to.",
};

pub const RECOVERY: Opt<'static> = Opt {
    long: "recovery",
    short: None,
    value: Some("FILE"),
    help: "The record that the recovery key was confirmed.",
};

/// An option that names a place, given as a plain path (the last one wins if it is given twice).
pub fn place(parsed: &Parsed<'_>, long: &str, to: &mut PathBuf) {
    if let Some(value) = parsed.value(long) {
        *to = PathBuf::from(value);
    }
}

/// The four options of every program, on the paths it starts with.
pub fn apply(parsed: &Parsed<'_>, paths: &mut Paths) {
    place(parsed, "repository", &mut paths.repository);
    place(parsed, "key", &mut paths.key);
    place(parsed, "pin", &mut paths.pin);
    place(parsed, "recovery", &mut paths.recovery);
}

#[cfg(test)]
mod tests;

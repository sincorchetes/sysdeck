//! A program for the tests: a flag, one option with a value and a short name for each.

use std::ffi::OsString;

use crate::{Opt, Rest, Spec, Version, Words};

pub const OPTIONS: &[Opt<'static>] = &[
    Opt {
        long: "quiet",
        short: Some('q'),
        value: None,
        help: "say less",
    },
    Opt {
        long: "all",
        short: Some('a'),
        value: None,
        help: "say all",
    },
    Opt {
        long: "panel",
        short: Some('p'),
        value: Some("ID"),
        help: "open this panel",
    },
    Opt {
        long: "check-config",
        short: None,
        value: Some("FILE"),
        help: "check a file",
    },
];

pub const VERSION: Version<'static> = Version {
    number: "1.2.3",
    commit: "abcd1234",
    also: &[("sysdeck-compositor", "1e8ebfa8")],
};

pub fn spec(rest: Rest) -> Spec<'static> {
    Spec {
        name: "demo",
        about: "A demo.",
        usage: "[OPTIONS]",
        options: OPTIONS,
        rest,
        words: Words::EN,
        version: VERSION,
    }
}

pub fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

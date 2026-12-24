//! The command line of `sysdeck-backup-custody` (`docs/design/cli.md`): one verb, `setup`, `seal` or
//! `status`, and the options that choose the places. Root runs it at a terminal; no unit does. The
//! table checks the verb and that every option has its value; what a value means (an owner is
//! `UID:GID`, a path is a path) is for `main` to say.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Rest, Spec, USAGE, Version, Words, handle};

const fn option(long: &'static str, value: &'static str, help: &'static str) -> Opt<'static> {
    Opt {
        long,
        short: None,
        value: Some(value),
        help,
    }
}

const OPTIONS: &[Opt<'static>] = &[
    option(
        "repository",
        "FILE",
        "The file with the folder of the repository.",
    ),
    option(
        "pin",
        "FILE",
        "The id of the repository that may be written to.",
    ),
    option(
        "recovery",
        "FILE",
        "The record that the recovery key was confirmed.",
    ),
    option("credential", "FILE", "The credential, sealed."),
    option("sealing", "FILE", "The line that says how it was sealed."),
    option(
        "from",
        "FILE",
        "The plain key that seal moves into custody.",
    ),
    option(
        "owner",
        "UID:GID",
        "The user of the repository, to give it to.",
    ),
    option(
        "systemd-creds",
        "PATH",
        "The program systemd-creds, if it is not where it is looked for.",
    ),
];

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-backup-custody",
    about: "Puts the key of the system backups in custody; root runs it at a terminal. setup makes the key, seals it, makes and pins the repository and confirms the recovery key; seal does the same for a repository that has its key in a file; status says where things stand and ends 0 only if all is well.",
    usage: "setup|seal|status [OPTIONS]",
    options: OPTIONS,
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Setup,
    Seal,
    Status,
}

/// What was asked.
#[derive(Debug)]
pub struct Request {
    pub verb: Verb,
    /// The options, by their long name and in the order they came.
    pub given: Vec<(String, String)>,
}

/// The verb and the options, or the code to end with after the help, the version or the reason has
/// been written. Nothing is done before this.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Request, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    let verb = match parsed.rest.as_slice() {
        [word] => match word.to_str() {
            Some("setup") => Some(Verb::Setup),
            Some("seal") => Some(Verb::Seal),
            Some("status") => Some(Verb::Status),
            _ => None,
        },
        _ => None,
    };
    let Some(verb) = verb else {
        let _ = write!(
            err,
            "{name}: give one of setup, seal or status\n{try_help} '{name} --help'.\n",
            name = SPEC.name,
            try_help = SPEC.words.try_help
        );
        return Err(USAGE);
    };
    let given = parsed
        .given
        .iter()
        .filter_map(|(name, value)| Some(((*name).to_owned(), value.clone()?)))
        .collect();
    Ok(Request { verb, given })
}

#[cfg(test)]
mod tests;

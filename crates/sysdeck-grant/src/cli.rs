//! The command line of `sysdeck-grant` (`docs/design/cli.md`): `list`, `enable NAME` or
//! `disable NAME`, where NAME is one of a closed list, and the options that say where things are.
//! Root runs it at a terminal; no unit does.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Rest, Spec, USAGE, Version, Words, handle};

use crate::Grant;

const fn option(long: &'static str, value: &'static str, help: &'static str) -> Opt<'static> {
    Opt {
        long,
        short: None,
        value: Some(value),
        help,
    }
}

pub const OPTIONS: &[Opt<'static>] = &[
    option(
        "grants",
        "FOLDER",
        "The folder of the rules that the package installed.",
    ),
    option(
        "tmpfiles-dir",
        "FOLDER",
        "The folder systemd-tmpfiles reads, where the rules of a grant are put.",
    ),
    option(
        "systemd-tmpfiles",
        "PATH",
        "The program systemd-tmpfiles, if it is not where it is looked for.",
    ),
    option(
        "udevadm",
        "PATH",
        "The program udevadm, if it is not where it is looked for.",
    ),
];

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-grant",
    about: "Gives a service of sysdeck the files of the system that it writes, and takes them away again; root runs it. Nothing is given when the package is installed. list says which grants are on; enable NAME writes down how the files are, puts the rules of the grant where systemd-tmpfiles reads them at every boot and has it apply them; disable NAME removes them and puts the files back as they were. NAME is one of groupd, repod, netd, selinuxd, sysctld or logindd; or powerd, fand or gpud, whose files of /sys udev gives while the grant is on, and which have udevadm run its rules again.",
    usage: "list | enable NAME | disable NAME [OPTIONS]",
    options: OPTIONS,
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    List,
    Enable(Grant),
    Disable(Grant),
}

/// What was asked.
#[derive(Debug)]
pub struct Request {
    pub verb: Verb,
    /// The options, by their long name and in the order they came.
    pub given: Vec<(String, String)>,
}

fn verb(words: &[OsString]) -> Result<Verb, String> {
    let words: Option<Vec<&str>> = words.iter().map(|word| word.to_str()).collect();
    let names = Grant::ALL.map(Grant::name).join(", ");
    match words.as_deref() {
        Some(["list"]) => Ok(Verb::List),
        Some([action @ ("enable" | "disable"), name]) => {
            let grant = Grant::named(name).ok_or(format!("a grant is one of {names}"))?;
            Ok(if *action == "enable" {
                Verb::Enable(grant)
            } else {
                Verb::Disable(grant)
            })
        }
        Some(["enable" | "disable"]) => Err(format!("say which grant: one of {names}")),
        _ => Err("give list, enable NAME or disable NAME".into()),
    }
}

/// The verb and the options, or the code to end with after the help, the version or the reason has
/// been written. Nothing is done before this.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Request, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    let verb = verb(&parsed.rest).map_err(|why| {
        let _ = write!(
            err,
            "{name}: {why}\n{try_help} '{name} --help'.\n",
            name = SPEC.name,
            try_help = SPEC.words.try_help
        );
        USAGE
    })?;
    let given = parsed
        .given
        .iter()
        .filter_map(|(name, value)| Some(((*name).to_owned(), value.clone()?)))
        .collect();
    Ok(Request { verb, given })
}

#[cfg(test)]
mod tests;

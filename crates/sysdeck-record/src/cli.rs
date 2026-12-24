//! The command line of `sysdeck-record` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors, in the language of the user. Only `sysdeck-wm` starts it, and what it
//! takes is what the window manager gives it (`crates/sysdeck-wm/src/record.rs` and `record/`, in
//! another workspace: no test crosses the two, so a change in one is a change in the other).

use std::ffi::OsString;
use std::io::Write;

use rust_i18n::t;
use sysdeck_cli::{Opt, OwnedWords, Rest, Spec, USAGE, Version, handle};

use crate::args::{Args, from_parsed};

const NAME: &str = "sysdeck-record";

/// The options with a value: its name in the help, and the key of its description.
const WITH_VALUE: [(&str, &str, &str); 5] = [
    ("sound", "mic|desktop|both", "opt_sound"),
    ("quality", "low|medium|high", "opt_quality"),
    ("folder", "PATH", "opt_folder"),
    ("output", "NAME", "opt_output"),
    ("window", "ID", "opt_window"),
];

/// Reads `args` in `locale`. `Ok` is what to record; `Err` is the code to end with, after the help,
/// the version or the reason has been written (to `out` or to `err`).
pub fn read(
    args: &[OsString],
    locale: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Args, u8> {
    let word = |key: &str| {
        let name = format!("cli.{key}");
        t!(&name, locale = locale).into_owned()
    };
    let owned = OwnedWords::from_fn(word);
    let about = word("about");
    let helps = WITH_VALUE.map(|(_, _, key)| word(key));
    let area_help = word("opt_area");
    let mut options: Vec<Opt<'_>> = WITH_VALUE
        .iter()
        .zip(&helps)
        .map(|((long, value, _), help)| Opt {
            long,
            short: None,
            value: Some(value),
            help,
        })
        .collect();
    options.push(Opt {
        long: "area",
        short: None,
        value: None,
        help: &area_help,
    });
    let spec = Spec {
        name: NAME,
        about: &about,
        usage: "[OPTION]... [--area X Y W H]",
        options: &options,
        rest: Rest::Collect,
        words: owned.words(),
        version: Version::HERE,
    };
    let parsed = handle(&spec, args, out, err)?;
    from_parsed(&parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            owned.words().try_help
        );
        USAGE
    })
}

#[cfg(test)]
mod tests;

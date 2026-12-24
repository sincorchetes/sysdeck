//! The command line of `sysdeck-entry-worker` (`docs/design/cli.md`): one table, read by the parser,
//! by `-h` and by the errors. The supervisor runs it, as root, with `SEAT VT` and the connection of
//! the greeter as its input; nobody types it. It has no catalog, so its words are the English ones.
//!
//! This only tells `-h`, `--version` and an option it does not have from the two words. Which seat
//! and which VT are good is what `Seat::from_args` decides, as before, so the worker refuses
//! exactly what it refused.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Parsed, Rest, Spec, USAGE, Version, Words, handle};

const NAME: &str = "sysdeck-entry-worker";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "One conversation of the login manager with the greeter and with PAM. The supervisor runs it, as root, with the connection of the greeter as its input.",
    usage: "SEAT VT",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// Reads `args`. `Ok` are the words after the options (`SEAT` and `VT`, to be checked by the
/// caller); `Err` is the code to end with, after the help, the version or the reason has been
/// written. Nothing is read from the input before that.
pub fn read(
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Vec<String>, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    words(parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<Vec<String>, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

fn words(parsed: Parsed<'_>) -> Result<Vec<String>, &'static str> {
    parsed
        .rest
        .into_iter()
        .map(|word| word.into_string().map_err(|_| "an argument is not text"))
        .collect()
}

#[cfg(test)]
mod tests;

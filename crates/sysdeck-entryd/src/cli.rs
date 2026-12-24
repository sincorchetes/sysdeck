//! The command line of `sysdeck-entryd` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. The unit gives it the number of the terminal where the greeter goes
//! (`sysdeck-entryd 1`); with none it is `1`. It runs as root and reads nothing else from outside,
//! so it has no catalog: its words are the English ones.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Parsed, Rest, Spec, USAGE, Version, Words, handle};

const NAME: &str = "sysdeck-entryd";

/// The terminal of the greeter when none is given.
pub const DEFAULT_VT: u32 = 1;

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The supervisor of the login manager: the socket of the greeter and a worker for each connection. VT is the number of the terminal where the greeter goes (default 1).",
    usage: "[VT]",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// Reads `args`. `Ok` is the number of the terminal; `Err` is the code to end with, after the help,
/// the version or the reason has been written. Nothing is touched before that.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<u32, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    terminal(&parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<u32, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

fn terminal(parsed: &Parsed<'_>) -> Result<u32, &'static str> {
    match parsed.rest.as_slice() {
        [] => Ok(DEFAULT_VT),
        [vt] => vt
            .to_str()
            .and_then(|vt| vt.parse().ok())
            .ok_or("VT is not a number"),
        _ => Err("give no more than one VT"),
    }
}

#[cfg(test)]
mod tests;

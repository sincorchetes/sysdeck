//! The command line of `sysdeck-fand` (`docs/design/cli.md`): one table, read by the parser, by `-h`
//! and by the errors. The unit starts it with nothing, and runs it again with `--restore` when the
//! service ends. It has no catalog, so its words are the English ones.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, Version, Words, handle};

const NAME: &str = "sysdeck-fand";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The service that holds a fan at a speed, for a while at a time.",
    usage: "[--restore]",
    options: &[Opt {
        long: "restore",
        short: None,
        value: None,
        help: "give every fan back to the control the chip had before, and leave: what the unit runs when the service ends",
    }],
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Serve the fans on the system bus.
    Serve,
    /// Give the fans back and leave.
    Restore,
}

/// Reads `args`. `Err` is the code to end with, after the help, the version or the reason has been
/// written. Nothing is touched before that.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Command, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    Ok(command(&parsed))
}

/// `read` on the arguments of the process, ending the process if it is not `Ok`.
pub fn from_env() -> Command {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ) {
        Ok(command) => command,
        Err(code) => std::process::exit(i32::from(code)),
    }
}

fn command(parsed: &Parsed<'_>) -> Command {
    if parsed.given.iter().any(|(name, _)| *name == "restore") {
        Command::Restore
    } else {
        Command::Serve
    }
}

#[cfg(test)]
mod tests;

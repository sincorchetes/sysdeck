//! The command line of `sysdeck-sessiond` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. The unit starts it with nothing; the window manager runs it with
//! `--power-button` when the button is pressed. It has no catalog, so its words are the English
//! ones.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, Version, Words, handle};

const NAME: &str = "sysdeck-sessiond";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The service of a session: the lid, the idleness, a low battery and locking before sleep.",
    usage: "[--power-button]",
    options: &[Opt {
        long: "power-button",
        short: None,
        value: None,
        help: "do what the user chose for the power button, and leave: what the window manager runs when it is pressed",
    }],
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Follow the session until it ends.
    Run,
    /// The power button was pressed: act once and leave.
    PowerButton,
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
    if parsed.given.iter().any(|(name, _)| *name == "power-button") {
        Command::PowerButton
    } else {
        Command::Run
    }
}

#[cfg(test)]
mod tests;

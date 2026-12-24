//! The command line of `sysdeck-keyringd` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. The unit starts the service with nothing; a key of the window manager
//! runs it with `lock`. It has no catalog, so its words are the English ones.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Parsed, Rest, Spec, USAGE, Version, Words, handle};

const NAME: &str = "sysdeck-keyringd";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The keyring of the session. With `lock` it asks the running service to lock the vault and leaves; it carries no secret.",
    usage: "[lock]",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Serve the keyring on the session bus.
    Serve,
    /// Ask the running service to lock, and leave.
    Lock,
}

/// Reads `args`. `Err` is the code to end with, after the help, the version or the reason has been
/// written. Nothing is touched before that.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Command, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    command(&parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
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

fn command(parsed: &Parsed<'_>) -> Result<Command, &'static str> {
    match parsed.rest.as_slice() {
        [] => Ok(Command::Serve),
        [word] if word == "lock" => Ok(Command::Lock),
        [_] => Err("the only command is `lock`"),
        _ => Err("give no more than one command"),
    }
}

#[cfg(test)]
mod tests;

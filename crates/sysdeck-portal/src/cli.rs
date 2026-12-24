//! The command line of `xdg-desktop-portal-sysdeck` (`docs/design/cli.md`): one table, read by the
//! parser, by `-h` and by the errors. `xdg-desktop-portal` starts it with nothing; `--try-capture
//! FILE` takes one picture to see whether the compositor lets it. It has no catalog of its own for
//! this: its words are the English ones.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, Version, Words, handle};

const NAME: &str = "xdg-desktop-portal-sysdeck";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The portal of sysdeck-wm: it asks the user, every time, before the screen is shared.",
    usage: "[--try-capture FILE]",
    options: &[Opt {
        long: "try-capture",
        short: None,
        value: Some("FILE"),
        help: "take one picture of the first screen, write it to FILE as a PPM and leave, to see whether the compositor lets this program see the screen",
    }],
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// Serve the portal on the session bus.
    Serve,
    /// One picture, written to the file.
    TryCapture(PathBuf),
}

/// Reads `args`. `Err` is the code to end with, after the help, the version or the reason has been
/// written. Nothing is touched before that.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Command, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    Ok(command(parsed))
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<Command, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

fn command(parsed: Parsed<'_>) -> Command {
    match parsed.given.into_iter().next() {
        Some((_, Some(file))) => Command::TryCapture(PathBuf::from(file)),
        _ => Command::Serve,
    }
}

#[cfg(test)]
mod tests;

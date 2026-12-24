//! The command line of `sysdeck-session-exec` (`docs/design/cli.md`): one table, read by the
//! parser, by `-h` and by the errors. The worker runs it, as root, with `[--keep-input] USER PROGRAM
//! [ARG...]`; nobody types it. It has no catalog, so its words are the English ones.
//!
//! `--keep-input` is read only before `USER`, as before. From `USER` on everything is the request
//! (`Rest::Verbatim`): the arguments of the program are never taken for options, so `-h` after the
//! program is the program's. What `USER` and `PROGRAM` may be is still `Request::parse`'s to say.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, Version, Words, handle};

const NAME: &str = "sysdeck-session-exec";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "Drops from root to USER and replaces itself with PROGRAM. The environment of the session comes on the input, as NAME=value entries each ended by a NUL.",
    usage: "[--keep-input] USER PROGRAM [ARGUMENT]...",
    options: &[Opt {
        long: "keep-input",
        short: None,
        value: None,
        help: "the environment ends with an empty entry, what follows is not read and PROGRAM gets the input as its own",
    }],
    rest: Rest::Verbatim,
    words: Words::EN,
    version: Version::HERE,
};

/// What the command line gave.
#[derive(Debug, PartialEq, Eq)]
pub struct Invocation {
    pub keep_input: bool,
    /// `USER`, `PROGRAM` and its arguments, as given.
    pub arguments: Vec<OsString>,
}

/// Reads `args`. `Err` is the code to end with, after the help, the version or the reason has been
/// written. Nothing is read from the input before that.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Invocation, u8> {
    let Parsed { given, rest } = handle(&SPEC, args, out, err)?;
    Ok(Invocation {
        keep_input: given.iter().any(|(name, _)| *name == "keep-input"),
        arguments: rest,
    })
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<Invocation, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

#[cfg(test)]
mod tests;

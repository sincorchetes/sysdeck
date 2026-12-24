//! What a program does with its arguments: reads them, and where they ask for the help or the
//! version, or are wrong, says so and says how it ends.

use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

use crate::{
    help::{fault, help},
    parse::{Outcome, Parsed, parse},
    spec::Spec,
};

/// The code of a clean end: `-h` and `--version`.
pub const OK: u8 = 0;
/// The code of arguments that are wrong.
pub const USAGE: u8 = 2;

/// `Ok` is what the program goes on with; `Err` is the code it ends with, after the text has been
/// written (the help and the version to `out`, an error to `err`).
pub fn handle<'a>(
    spec: &'a Spec<'a>,
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Parsed<'a>, u8> {
    match parse(spec, args) {
        Ok(Outcome::Run(parsed)) => Ok(parsed),
        Ok(Outcome::Help) => say(out, &help(spec), OK),
        Ok(Outcome::Version) => say(out, &spec.version.render(spec.name), OK),
        Err(wrong) => say(err, &fault(spec, &wrong), USAGE),
    }
}

fn say<T>(to: &mut dyn Write, text: &str, code: u8) -> Result<T, u8> {
    // A closed pipe (`sysdeck --help | head`) is not a reason to fail.
    let _ = to.write_all(text.as_bytes());
    Err(code)
}

/// `handle` on the arguments of the process and its standard output and error.
pub fn from_env<'a>(spec: &'a Spec<'a>) -> Result<Parsed<'a>, ExitCode> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    handle(
        spec,
        &args,
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    )
    .map_err(ExitCode::from)
}

#[cfg(test)]
mod tests;

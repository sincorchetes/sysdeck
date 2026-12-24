//! For the programs that take no arguments at all, most of the services: they answer `-h` and
//! `--version`, and anything else is refused, before they touch anything. How systemd starts them
//! does not change: a unit that gave one an argument would now find it refused, and a test
//! (`tests/units.rs`) reads the units to say that none does.

use std::{ffi::OsString, io::Write};

use crate::{
    run::handle,
    spec::{Rest, Spec, Words},
    version::Version,
};

/// `Ok` if `args` is empty; else the code to end with, after the help, the version or the
/// reason has been written.
pub fn plain_in(
    name: &str,
    about: &str,
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), u8> {
    let spec = Spec {
        name,
        about,
        usage: "[-h | -V]",
        options: &[],
        rest: Rest::Refuse,
        words: Words::EN,
        version: Version::HERE,
    };
    handle(&spec, args, out, err).map(|_| ())
}

/// `plain_in` on the arguments of the process and its standard output and error: the first thing
/// a program that takes none does.
pub fn plain(name: &str, about: &str) -> Result<(), u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    plain_in(
        name,
        about,
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

/// `plain`, ending the process with the code if it is not `Ok`. For a `main` that has no `ExitCode`
/// to give back (an `async` one that returns a `Result`).
pub fn plain_or_exit(name: &str, about: &str) {
    if let Err(code) = plain(name, about) {
        std::process::exit(i32::from(code));
    }
}

#[cfg(test)]
mod tests;

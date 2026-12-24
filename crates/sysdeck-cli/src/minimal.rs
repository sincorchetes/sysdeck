//! For the tools of the tests, which take a command word and what it needs (`probe run vg lv
//! --verbose`): they answer `-h` and `--version`, and everything from the command word on is
//! theirs, untouched, as before. No options of their own are read here, so what the test tools
//! did with their arguments does not change.

use std::{ffi::OsString, io::Write};

use crate::{
    parse::Parsed,
    run::{USAGE, handle},
    spec::{Rest, Spec, Words},
    version::Version,
};

/// What follows the first word that is not `-h` or `--version`, as text. `Err` is the code to end
/// with, after the help, the version or the reason has been written. An argument that is not text
/// is refused: these tools read their arguments as text.
pub fn minimal_in(
    name: &str,
    about: &str,
    usage: &str,
    args: &[OsString],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Vec<String>, u8> {
    let spec = Spec {
        name,
        about,
        usage,
        options: &[],
        rest: Rest::Verbatim,
        words: Words::EN,
        version: Version::HERE,
    };
    let Parsed { rest, .. } = handle(&spec, args, out, err)?;
    rest.into_iter()
        .map(|argument| argument.into_string())
        .collect::<Result<Vec<String>, _>>()
        .map_err(|_| {
            let _ = write!(
                err,
                "{name}: an argument is not text\n{} '{name} --help'.\n",
                spec.words.try_help
            );
            USAGE
        })
}

/// `minimal_in` on the arguments of the process and its standard output and error: the first thing
/// the tool does.
pub fn minimal(name: &str, about: &str, usage: &str) -> Result<Vec<String>, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    minimal_in(
        name,
        about,
        usage,
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

#[cfg(test)]
mod tests;

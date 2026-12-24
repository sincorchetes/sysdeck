//! The command line of `sysdeck-clipboard` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. It takes one `TYPE` of content and reads the content on its input. It has
//! no catalog (the programs that start it say what went wrong in their own words), so its words are
//! the English ones.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Parsed, Rest, Spec, USAGE, Version, Words, handle};
use sysdeck_clipboard::is_type;

const NAME: &str = "sysdeck-clipboard";

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "Copies what comes in on its input and keeps it on the clipboard until something else is copied. TYPE is the type of the content, as text/plain or image/png.",
    usage: "TYPE < CONTENT",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// Reads `args`. `Ok` is the type of the content; `Err` is the code to end with, after the help,
/// the version or the reason has been written. Nothing is read from the input before that.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<String, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    kind(&parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<String, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

fn kind(parsed: &Parsed<'_>) -> Result<String, &'static str> {
    let [kind] = parsed.rest.as_slice() else {
        return Err("give one TYPE of content");
    };
    kind.to_str()
        .filter(|kind| is_type(kind))
        .map(str::to_owned)
        .ok_or("that is not a type of content")
}

#[cfg(test)]
mod tests;

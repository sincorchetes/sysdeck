//! The command line of `sysdeck-confirm` (`docs/design/cli.md`): one word from a closed list, which
//! says what is asked. Nothing else is taken: the name of a screen or of a window comes from
//! whoever asked, and is not shown.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Fault, Rest, Spec, USAGE, Version, Words, fault, handle};

const SPEC: Spec<'static> = Spec {
    name: "sysdeck-confirm",
    about: "The box of the sysdeck window manager that asks before a recording that a program asked for starts.",
    usage: "record-screen | record-window | record-area",
    options: &[],
    rest: Rest::Collect,
    words: Words::EN,
    version: Version::HERE,
};

/// What the user is asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Screen,
    Window,
    Area,
}

/// The one of the list that a word names.
fn asked(word: &OsString) -> Option<Asked> {
    match word.to_str()? {
        "record-screen" => Some(Asked::Screen),
        "record-window" => Some(Asked::Window),
        "record-area" => Some(Asked::Area),
        _ => None,
    }
}

/// Reads `args`. `Err` is the code to end with, after the help, the version or the reason has been
/// written. Exactly one word of the list is taken.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Asked, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    if let [word] = parsed.rest.as_slice()
        && let Some(asked) = asked(word)
    {
        return Ok(asked);
    }
    // A closed pipe is not a reason to fail another way.
    let _ = err.write_all(fault(&SPEC, &refused(&parsed.rest)).as_bytes());
    Err(USAGE)
}

/// Why what was given is not one word of the list: none, one too many, or one that is not on it.
fn refused(rest: &[OsString]) -> Fault {
    match rest {
        [] => Fault::MissingValue(SPEC.usage.to_owned()),
        [_, extra, ..] => Fault::Unexpected(extra.to_string_lossy().into_owned()),
        [word] => Fault::Unexpected(word.to_string_lossy().into_owned()),
    }
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<Asked, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

#[cfg(test)]
mod tests;

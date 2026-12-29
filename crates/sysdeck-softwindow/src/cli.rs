//! The command line of `sysdeck-softwindow` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. One option that says what the window opens as, and it is required.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Rest, Spec, USAGE, Version, Words, handle};

use crate::mode::Mode;

const NAME: &str = "sysdeck-softwindow";

/// Reads `args`. `Ok` is what the window opens as; `Err` is the code to end with, after the help,
/// the version or the reason has been written.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Mode, u8> {
    let options = [Opt {
        long: "greeter",
        short: None,
        value: None,
        help: "open as the login screen, for the kiosk compositor when there is no GPU",
    }];
    let spec = Spec {
        name: NAME,
        about: "A terminal program in a window drawn with the CPU and wl_shm, with no GPU.",
        usage: "--greeter",
        options: &options,
        rest: Rest::Refuse,
        words: Words::EN,
        version: Version::HERE,
    };
    let parsed = handle(&spec, args, out, err)?;
    match parsed.given.as_slice() {
        [("greeter", _)] => Ok(Mode::Greeter),
        _ => {
            let _ = write!(
                err,
                "{NAME}: say what to open: --greeter\n{} '{NAME} --help'.\n",
                Words::EN.try_help
            );
            Err(USAGE)
        }
    }
}

/// `read` on the arguments of the process.
pub fn from_env() -> Result<Mode, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

#[cfg(test)]
mod tests;

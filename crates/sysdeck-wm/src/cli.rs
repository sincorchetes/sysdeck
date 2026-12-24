//! The command line of `sysdeck-wm` (`docs/design/cli.md`): one table, read by the parser, by `-h`
//! and by the errors. Its own options are read only up to the first word that is not one: from
//! there on everything is the program to start and its arguments, untouched (`Rest::Verbatim`),
//! so `sysdeck-wm foot -h` starts `foot -h` and `sysdeck-wm -- -odd --arg` starts `-odd`.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, USAGE, Words, handle};

use crate::build_info::VERSION;

const NAME: &str = "sysdeck-wm";

const OPTIONS: &[Opt<'static>] = &[
    Opt {
        long: "gpu-report",
        short: None,
        value: None,
        help: "write what each graphics card gives the compositor, for a report, and leave",
    },
    Opt {
        long: "hdr-status",
        short: None,
        value: None,
        help: "say whether each monitor of the session is driven in HDR, and leave",
    },
    Opt {
        long: "check",
        short: None,
        value: None,
        help: "read the FILEs of the configuration (with none: wm.conf and wm-rules.conf of the user) and say what is wrong, and leave",
    },
];

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The window manager. With a PROGRAM, it is started inside it, with its ARGUMENTs; everything after PROGRAM is the program's.",
    usage: "[OPTION] [PROGRAM [ARGUMENT]...]",
    options: OPTIONS,
    rest: Rest::Verbatim,
    words: Words::EN,
    version: VERSION,
};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// The compositor, with the program to start in it, if any, and its arguments.
    Run(Vec<OsString>),
    GpuReport,
    HdrStatus,
    /// The files to look at; none means the ones of the user.
    Check(Vec<OsString>),
}

/// Reads the arguments of the process. `Err` is the code to end with, after the help, the version
/// or the reason has been written.
pub fn from_env() -> Result<Command, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Command, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    command(parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

fn command(parsed: Parsed<'_>) -> Result<Command, &'static str> {
    let Parsed { given, rest } = parsed;
    let mut modes = given.iter().map(|(name, _)| *name);
    let Some(mode) = modes.next() else {
        return Ok(Command::Run(rest));
    };
    if modes.next().is_some() {
        return Err("only one of --gpu-report, --hdr-status and --check can be given");
    }
    match mode {
        "check" => Ok(Command::Check(rest)),
        _ if !rest.is_empty() => Err("this option takes no program and no file"),
        "gpu-report" => Ok(Command::GpuReport),
        _ => Ok(Command::HdrStatus),
    }
}

#[cfg(test)]
mod tests;

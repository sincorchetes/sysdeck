//! The command line of `sysdeck-kiosk` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. So far it only runs the benchmark of the scanout.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, USAGE, Version, Words, handle};

use crate::bench::Scenario;

const NAME: &str = "sysdeck-kiosk";
const DEFAULT_CARD: &str = "/dev/dri/card0";
const DEFAULT_SECONDS: u64 = 10;
/// More than this is a typing mistake, not a measurement.
const MAX_SECONDS: u64 = 600;

const OPTIONS: &[Opt<'static>] = &[
    Opt {
        long: "card",
        short: None,
        value: Some("PATH"),
        help: "the device of the card (default /dev/dri/card0)",
    },
    Opt {
        long: "scenario",
        short: None,
        value: Some("NAME"),
        help: "blink, cursor (default) or full: what the benchmark repaints",
    },
    Opt {
        long: "seconds",
        short: None,
        value: Some("N"),
        help: "how long to run, 1 to 600 (default 10)",
    },
    Opt {
        long: "keep-mapping",
        short: None,
        value: None,
        help: "map each buffer once and keep it, instead of at every frame",
    },
    Opt {
        long: "through-seat",
        short: None,
        value: None,
        help: "open the card through the seat (logind or seatd), as the login screen does, and not as a file",
    },
    Opt {
        long: "keys",
        short: None,
        value: None,
        help: "print the keys of the machine as the kiosk takes them, for --seconds, and end",
    },
];

const SPEC: Spec<'static> = Spec {
    name: NAME,
    about: "The compositor of the login screen. So far: shows a picture on the first connected output through dumb buffers only and says what it cost. It needs the card to itself.",
    usage: "[OPTION]...",
    options: OPTIONS,
    rest: Rest::Refuse,
    words: Words::EN,
    version: Version::HERE,
};

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub struct Bench {
    pub card: PathBuf,
    pub scenario: Scenario,
    pub limit: Duration,
    /// Map each buffer once and keep it, instead of at every frame.
    pub keep_mapping: bool,
    /// Open the card through the seat, as the login screen does, and not as a file.
    pub through_seat: bool,
    /// Print the keys instead of running the benchmark.
    pub keys: bool,
}

/// Reads the arguments of the process. `Err` is the code to end with, after the help, the version
/// or the reason has been written.
pub fn from_env() -> Result<Bench, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Bench, u8> {
    let parsed = handle(&SPEC, args, out, err)?;
    bench(&parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            SPEC.words.try_help
        );
        USAGE
    })
}

fn bench(parsed: &Parsed<'_>) -> Result<Bench, String> {
    let card = parsed.value("card").unwrap_or(DEFAULT_CARD);
    let scenario = match parsed.value("scenario") {
        Some(name) => Scenario::parse(name).ok_or("the scenario is blink, cursor or full")?,
        None => Scenario::Cursor,
    };
    let seconds = match parsed.value("seconds") {
        Some(text) => text
            .parse::<u64>()
            .map_err(|_| "the seconds are a number")?,
        None => DEFAULT_SECONDS,
    };
    if seconds == 0 || seconds > MAX_SECONDS {
        return Err(format!("the seconds are 1 to {MAX_SECONDS}"));
    }
    Ok(Bench {
        card: PathBuf::from(card),
        scenario,
        limit: Duration::from_secs(seconds),
        keep_mapping: parsed.has("keep-mapping"),
        through_seat: parsed.has("through-seat"),
        keys: parsed.has("keys"),
    })
}

#[cfg(test)]
mod tests;

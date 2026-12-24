//! The command line of `sysdeck-window` (`docs/design/cli.md`): one table, read by the parser, by
//! `-h` and by the errors. It takes what it always took: nothing, or one option. It has no
//! catalog (the window only draws the program that runs in it), so its words are the English ones.

use std::ffi::OsString;
use std::io::Write;

use sysdeck_cli::{Opt, Parsed, Rest, Spec, USAGE, Version, Words, handle};

use super::{Mode, Panel};

const NAME: &str = "sysdeck-window";

/// The options that are only there or not, and what each opens the window as.
const FLAGS: [(&str, Mode, &str); 4] = [
    (
        "terminal",
        Mode::Terminal,
        "open as a terminal that fills the window",
    ),
    ("apps", Mode::Apps, "open as the launcher of applications"),
    ("power", Mode::Power, "open as the menu of the session"),
    (
        "greeter",
        Mode::Greeter,
        "open as the login screen, for the kiosk compositor that greetd starts",
    ),
];

/// Reads `args`. `Ok` is what the window opens as; `Err` is the code to end with, after the help,
/// the version or the reason has been written.
pub fn read(args: &[OsString], out: &mut dyn Write, err: &mut dyn Write) -> Result<Mode, u8> {
    let panels = Panel::ALL.map(Panel::key).join("|");
    let mut options: Vec<Opt<'_>> = FLAGS
        .iter()
        .map(|(long, _, help)| Opt {
            long,
            short: None,
            value: None,
            help,
        })
        .collect();
    options.push(Opt {
        long: "panel",
        short: None,
        value: Some(&panels),
        help: "open one panel alone, as the bar asks for the settings of an indicator",
    });
    let spec = Spec {
        name: NAME,
        about: "sysdeck in a window of its own, drawn with the GPU. With no option it opens the dashboard.",
        usage: "[OPTION]",
        options: &options,
        rest: Rest::Refuse,
        words: Words::EN,
        version: Version::HERE,
    };
    let parsed = handle(&spec, args, out, err)?;
    mode(&parsed).map_err(|reason| {
        let _ = write!(
            err,
            "{NAME}: {reason}\n{} '{NAME} --help'.\n",
            Words::EN.try_help
        );
        USAGE
    })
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

fn mode(parsed: &Parsed<'_>) -> Result<Mode, String> {
    let [(name, value)] = parsed.given.as_slice() else {
        return match parsed.given.is_empty() {
            true => Ok(Mode::Dashboard),
            false => Err("only one option can be given".to_owned()),
        };
    };
    if *name == "panel" {
        let key = value.as_deref().unwrap_or_default();
        return Panel::from_key(key)
            .map(Mode::Panel)
            .ok_or_else(|| format!("unknown panel: {}", shown(key)));
    }
    FLAGS
        .iter()
        .find(|(long, _, _)| long == name)
        .map(|(_, mode, _)| *mode)
        .ok_or_else(|| format!("unknown option: {name}"))
}

/// The key of a refused panel is typed by anyone: what would move the cursor is not echoed.
fn shown(key: &str) -> String {
    key.chars()
        .take(64)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;

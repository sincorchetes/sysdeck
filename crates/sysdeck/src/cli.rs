//! The command line of `sysdeck` (`docs/design/cli.md`): one table, read by the parser, by `-h` and
//! by the errors, in the language of the user. What it takes is the same that the hand-written
//! reading took: nothing, or one option.

use std::{ffi::OsString, io::Write, path::PathBuf};

use rust_i18n::t;
use sysdeck_cli::{Opt, Parsed, Rest, Spec, USAGE, Version, Words, handle};

const NAME: &str = "sysdeck";

/// The panels the bar opens with `--panel`, and the keys of the calculator and of the files:
/// the ones its indicators have a menu for, or a key. Nothing else is taken from the command
/// line.
pub const ASKED_BY_NAME: [&str; 8] = [
    "wifi",
    "vpn",
    "ethernet",
    "audio",
    "bluetooth",
    "backups",
    "calc",
    "files",
];

/// The options that take one word and do one step with no screen, and the words they take.
/// `desktop_keys` says what each does with its word.
const KEYS: [(&str, &str); 6] = [
    (
        "brightness",
        "screen-up|screen-down|keyboard-up|keyboard-down|keyboard-cycle",
    ),
    ("volume", "up|down|mute|mic-mute|noise-cancel"),
    ("media", "play-pause|next|previous|stop"),
    ("touchpad", "on|off"),
    ("open", "mail|web"),
    ("radio", "wifi|bluetooth|airplane"),
];

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Dashboard,
    Terminal,
    Apps,
    Power,
    Panel(String),
    /// One of the keys of the desktop: the flag with its dashes (`--volume`) and its word.
    Key {
        flag: String,
        word: String,
    },
    CheckConfig(PathBuf),
}

/// Reads `args` in `locale`. `Ok` is what to do; `Err` is the code to end with, after the help, the
/// version or the reason has been written (to `out` or to `err`).
pub fn read(
    args: &[OsString],
    locale: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Command, u8> {
    let word = |key: &str| {
        let name = format!("cli.{key}");
        t!(&name, locale = locale).into_owned()
    };
    let about = word("about");
    let panels = ASKED_BY_NAME.join("|");
    let rows = options(&|name| word(&format!("opt_{name}")), &panels);
    let table: Vec<Opt<'_>> = rows.iter().map(Row::as_opt).collect();
    let (usage, listed, help, version) = (
        word("usage"),
        word("options"),
        word("help"),
        word("version"),
    );
    let (unknown_option, missing_value, takes_no_value) = (
        word("unknown_option"),
        word("missing_value"),
        word("takes_no_value"),
    );
    let (unexpected, not_text, too_many) = (word("unexpected"), word("not_text"), word("too_many"));
    let (too_long, try_help) = (word("too_long"), word("try_help"));
    let spec = Spec {
        name: NAME,
        about: &about,
        usage: "[OPTION]",
        options: &table,
        rest: Rest::Refuse,
        words: Words {
            usage: &usage,
            options: &listed,
            help: &help,
            version: &version,
            unknown_option: &unknown_option,
            missing_value: &missing_value,
            takes_no_value: &takes_no_value,
            unexpected: &unexpected,
            not_text: &not_text,
            too_many: &too_many,
            too_long: &too_long,
            try_help: &try_help,
        },
        version: Version::HERE,
    };
    let parsed = handle(&spec, args, out, err)?;
    command(&parsed).map_err(|reason| {
        let reason = match reason {
            Refused::OnlyOne => word("only_one"),
            Refused::Panel(name) => format!("{}: {}", word("unknown_panel"), shown(&name)),
        };
        let _ = write!(err, "{NAME}: {reason}\n{try_help} '{NAME} --help'.\n");
        USAGE
    })
}

/// An option with the words of its row owned, so that the table can borrow them.
struct Row {
    long: &'static str,
    value: Option<String>,
    help: String,
}

impl Row {
    fn as_opt(&self) -> Opt<'_> {
        Opt {
            long: self.long,
            short: None,
            value: self.value.as_deref(),
            help: &self.help,
        }
    }
}

fn options(help: &dyn Fn(&str) -> String, panels: &str) -> Vec<Row> {
    let flag = |long: &'static str| Row {
        long,
        value: None,
        help: help(long),
    };
    let mut rows = vec![flag("terminal"), flag("apps"), flag("power")];
    rows.push(Row {
        value: Some(panels.to_owned()),
        ..flag("panel")
    });
    for (long, words) in KEYS {
        rows.push(Row {
            value: Some(words.to_owned()),
            ..flag(long)
        });
    }
    rows.push(Row {
        value: Some("FILE".to_owned()),
        long: "check-config",
        help: help("check_config"),
    });
    rows
}

enum Refused {
    OnlyOne,
    Panel(String),
}

fn command(parsed: &Parsed<'_>) -> Result<Command, Refused> {
    let [(name, value)] = parsed.given.as_slice() else {
        return if parsed.given.is_empty() {
            Ok(Command::Dashboard)
        } else {
            Err(Refused::OnlyOne)
        };
    };
    let word = value.clone().unwrap_or_default();
    Ok(match *name {
        "terminal" => Command::Terminal,
        "apps" => Command::Apps,
        "power" => Command::Power,
        "panel" if ASKED_BY_NAME.contains(&word.as_str()) => Command::Panel(word),
        "panel" => return Err(Refused::Panel(word)),
        "check-config" => Command::CheckConfig(PathBuf::from(word)),
        key => Command::Key {
            flag: format!("--{key}"),
            word,
        },
    })
}

/// The name of a refused panel is typed by anyone: not echoed with what would move the cursor.
fn shown(name: &str) -> String {
    name.chars()
        .take(64)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;

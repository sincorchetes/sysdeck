//! The command line of `sysdeck-shot` (`docs/design/cli.md`): `FILE`, and what to keep of it. One
//! table, read by the parser, by `-h` and by the errors, in the language of the user. It takes what
//! `sysdeck-wm` gives it: `FILE`, `FILE --select`, `FILE --pick` and `FILE --crop X Y W H`.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use rust_i18n::t;
use sysdeck_cli::{Opt, OwnedWords, Parsed, Rest, Spec, USAGE, Version, handle};

use crate::image::Area;

const NAME: &str = "sysdeck-shot";

// The shapes taken here are the ones `sysdeck-wm` builds in `crates/sysdeck-wm/src/shot.rs`
// (`hand_over`), in another workspace: no test crosses the two, so a change in one is a change in
// the other.

/// What to keep of the picture.
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    All,
    Select,
    /// Drag over the picture to say which part of the screen to record.
    Pick,
    Crop(Area),
}

/// The picture to read, and what to keep of it.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub file: PathBuf,
    pub mode: Mode,
}

/// Why the arguments are not a request: the key of the sentence in the catalog.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    OnlyOne,
    Files,
    Numbers,
}

impl Refused {
    const fn key(&self) -> &'static str {
        match self {
            Self::OnlyOne => "only_one",
            Self::Files => "files",
            Self::Numbers => "numbers",
        }
    }
}

/// Reads `args` in `locale`. `Ok` is what to do; `Err` is the code to end with, after the help, the
/// version or the reason has been written. The picture is not touched before that.
pub fn read(
    args: &[OsString],
    locale: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Request, u8> {
    let word = |key: &str| {
        let name = format!("cli.{key}");
        t!(&name, locale = locale).into_owned()
    };
    let (about, select, pick, crop) = (
        word("about"),
        word("opt_select"),
        word("opt_pick"),
        word("opt_crop"),
    );
    let owned = OwnedWords::from_fn(word);
    let flag = |long, help| Opt {
        long,
        short: None,
        value: None,
        help,
    };
    let options = [
        flag("select", &select),
        flag("pick", &pick),
        flag("crop", &crop),
    ];
    let spec = Spec {
        name: NAME,
        about: &about,
        usage: "FILE [--select | --pick | --crop X Y W H]",
        options: &options,
        rest: Rest::Collect,
        words: owned.words(),
        version: Version::HERE,
    };
    let parsed = handle(&spec, args, out, err)?;
    request(&parsed).map_err(|refused| {
        let _ = write!(
            err,
            "{NAME}: {}\n{} '{NAME} --help'.\n",
            word(refused.key()),
            owned.words().try_help
        );
        USAGE
    })
}

/// `read` on the arguments of the process.
pub fn from_env(locale: &str) -> Result<Request, u8> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    read(
        &args,
        locale,
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

fn request(parsed: &Parsed<'_>) -> Result<Request, Refused> {
    let names: Vec<&str> = parsed.given.iter().map(|(name, _)| *name).collect();
    let (file, mode) = match (names.as_slice(), parsed.rest.as_slice()) {
        ([], [file]) => (file, Mode::All),
        (["select"], [file]) => (file, Mode::Select),
        (["pick"], [file]) => (file, Mode::Pick),
        (["crop"], [file, x, y, width, height]) => (
            file,
            Mode::Crop(Area {
                x: number(x)?,
                y: number(y)?,
                width: number(width)?,
                height: number(height)?,
            }),
        ),
        ([] | ["select" | "pick" | "crop"], _) => return Err(Refused::Files),
        _ => return Err(Refused::OnlyOne),
    };
    Ok(Request {
        file: PathBuf::from(file),
        mode,
    })
}

fn number(text: &OsString) -> Result<u32, Refused> {
    text.to_str()
        .and_then(|text| text.parse().ok())
        .ok_or(Refused::Numbers)
}

#[cfg(test)]
mod tests;

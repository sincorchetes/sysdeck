//! `sysdeck-shot FILE [--select | --pick | --crop X Y W H]`: what `sysdeck-wm` starts with the picture
//! it just took (see `docs/design/screenshots.md`). It keeps all of it, a part, or the part the
//! user drags over; saves it, copies it and says so.

#![forbid(unsafe_code)]

mod image;
mod keep;
mod save;
mod screen;
mod select;

use std::error::Error;
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::ExitCode;

use sysdeck_core::locale::resolve_locale;
use sysdeck_monitors::{Folders, capture};

use crate::image::{Area, Image};

rust_i18n::i18n!("locales", fallback = "en-US");

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    All,
    Select,
    /// Drag over the picture to say which part of the screen to record.
    Pick,
    Crop(Area),
}

fn main() -> ExitCode {
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-shot: {error}");
            keep::tell_failure(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (file, mode) =
        parse(&arguments).ok_or("usage: sysdeck-shot FILE [--select | --pick | --crop X Y W H]")?;
    let image = File::open(&file).map_err(Box::from).and_then(Image::read);
    // The picture of the whole screen stays no longer than it takes to read it.
    let _ = fs::remove_file(&file);
    let image: Image = image?;
    let area = match mode {
        Mode::All => Some(image.whole()),
        Mode::Crop(area) => Some(area),
        Mode::Select => screen::choose(&image)?,
        // Nothing is kept: the part chosen is told to whoever is waiting for it.
        Mode::Pick => return pick(&image),
    };
    match area.and_then(|area| image.cut(area)) {
        Some(part) => keep::keep(&part),
        // Given up: nothing is kept.
        None => Ok(()),
    }
}

/// Lets the user drag over the picture and says, in the folder of the session, which part
/// was chosen: the compositor starts the recording of it. Giving up says nothing.
fn pick(image: &Image) -> Result<(), Box<dyn Error>> {
    let Some(area) = screen::choose(image)? else {
        return Ok(());
    };
    let display = std::env::var_os("SYSDECK_WM_DISPLAY").ok_or("there is no compositor to tell")?;
    let folders = Folders::of_user(&display).ok_or("there is no folder to tell it in")?;
    capture::pick(&folders, [area.x, area.y, area.width, area.height])?;
    Ok(())
}

fn parse(arguments: &[String]) -> Option<(PathBuf, Mode)> {
    let (file, rest) = arguments.split_first()?;
    let number = |text: &String| text.parse::<u32>().ok();
    let mode = match rest {
        [] => Mode::All,
        [only] if only == "--select" => Mode::Select,
        [only] if only == "--pick" => Mode::Pick,
        [flag, x, y, width, height] if flag == "--crop" => Mode::Crop(Area {
            x: number(x)?,
            y: number(y)?,
            width: number(width)?,
            height: number(height)?,
        }),
        _ => return None,
    };
    Some((PathBuf::from(file), mode))
}

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    fn parsed(words: &[&str]) -> Option<(PathBuf, Mode)> {
        let words: Vec<String> = words.iter().map(ToString::to_string).collect();
        parse(&words)
    }

    #[test]
    fn the_arguments_say_what_is_kept() {
        let file = PathBuf::from("f");
        assert_eq!(parsed(&["f"]), Some((file.clone(), Mode::All)));
        assert_eq!(
            parsed(&["f", "--select"]),
            Some((file.clone(), Mode::Select))
        );
        assert_eq!(parsed(&["f", "--pick"]), Some((file.clone(), Mode::Pick)));
        let area = Area {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        };
        assert_eq!(
            parsed(&["f", "--crop", "1", "2", "3", "4"]),
            Some((file, Mode::Crop(area)))
        );
        for wrong in [
            &[][..],
            &["f", "--other"],
            &["f", "--other", "1", "2", "3", "4"],
            &["f", "--crop", "1", "2", "3"],
            &["f", "--crop", "1", "2", "3", "x"],
        ] {
            assert_eq!(parsed(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn every_word_is_in_every_language() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}

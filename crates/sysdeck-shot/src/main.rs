//! `sysdeck-shot FILE [--select | --pick | --crop X Y W H]`: what `sysdeck-wm` starts with the picture
//! it just took (see `docs/design/screenshots.md`). It keeps all of it, a part, or the part the
//! user drags over; saves it, copies it and says so.

#![forbid(unsafe_code)]

mod cli;
mod image;
mod keep;
mod screen;
mod select;

use std::error::Error;
use std::fs::{self, File};
use std::process::ExitCode;

use sysdeck_core::locale::resolve_locale;
use sysdeck_monitors::{Folders, capture};

use crate::cli::{Mode, Request};
use crate::image::Image;

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    // Read before anything is touched: the help and a wrong argument leave the picture alone.
    let request = match cli::from_env(&rust_i18n::locale()) {
        Ok(request) => request,
        Err(code) => return ExitCode::from(code),
    };
    match run(request) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-shot: {error}");
            keep::tell_failure(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run(request: Request) -> Result<(), Box<dyn Error>> {
    let Request { file, mode } = request;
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

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    #[test]
    fn every_word_is_in_every_language() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}

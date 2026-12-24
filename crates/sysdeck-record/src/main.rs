//! `sysdeck-record`: records the screen of `sysdeck-wm` to a video, started by its key
//! (`Ctrl+Print`, with `Shift` the sound too) and stopped by the same key. See
//! `docs/design/screencast.md`.

#![forbid(unsafe_code)]

mod args;
mod cli;
mod feed;
mod ffmpeg;
mod frames;
mod notify;
mod output;
mod piece;
mod quality;
mod said;
mod segments;
mod session;
mod sound;

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::process::ExitCode;

use jiff::ZonedDateTime;
use rust_i18n::t;
use sysdeck_core::locale::resolve_locale;
use sysdeck_monitors::{Folders, capture, record as marker};
use wayland_client::Connection;

use session::{FINISH_WAIT, STALL_WAIT, Settings, follow, record};

rust_i18n::i18n!("locales", fallback = "en-US");

const ENCODER: &str = "SYSDECK_RECORD_FFMPEG";

fn main() -> ExitCode {
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    let args = match read_arguments() {
        Ok(args) => args,
        Err(code) => return ExitCode::from(code),
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-record: {error}");
            notify::tell(&t!("record.failed"), &error.to_string());
            ExitCode::FAILURE
        }
    }
}

/// The help and the version go to the output; a wrong command line is said on the error output and,
/// as the window manager started this program with nobody looking, in a notification too.
fn read_arguments() -> Result<args::Args, u8> {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let mut said = Vec::new();
    let result = cli::read(
        &arguments,
        &rust_i18n::locale(),
        &mut std::io::stdout().lock(),
        &mut said,
    );
    if let Err(code) = &result {
        let said = String::from_utf8_lossy(&said);
        eprint!("{said}");
        if *code != sysdeck_cli::OK {
            notify::tell(
                &t!("record.failed"),
                said.lines().next().unwrap_or_default(),
            );
        }
    }
    result
}

fn run(args: &args::Args) -> Result<(), Box<dyn Error>> {
    // The connection the compositor gave this program, and where it says that recording stops.
    let connection = Connection::connect_to_env()?;
    let folders = env::var_os("SYSDECK_WM_DISPLAY")
        .as_ref()
        .and_then(Folders::of_user)
        .ok_or("there is no folder to be told to stop in")?;
    let folder = output::folder(args.folder.clone())?;
    let settings = Settings {
        encoder: env::var_os(ENCODER).unwrap_or_else(|| OsString::from("ffmpeg")),
        folder: &folder,
        sound: args.sound,
        quality: args.quality,
        crop: args.area,
        finish_wait: FINISH_WAIT,
        stall_wait: STALL_WAIT,
        stop_asked: &|| capture::stop_asked(&folders),
        paused: &|| capture::paused(&folders),
    };
    let begun = ZonedDateTime::now();
    // Said so that the bar can show that the screen is being recorded, and for how long.
    let _ = marker::set_active(&folders, u64::try_from(begun.timestamp().as_second()).ok());
    let saved = record(follow(connection, args.target()), &settings, &begun);
    // What was asked is done, whether or not it came out.
    let _ = marker::set_active(&folders, None);
    let _ = capture::clear_stop(&folders);
    let _ = capture::clear_pause(&folders);
    let file = saved?;
    notify::tell(&t!("record.saved"), &file.to_string_lossy());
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

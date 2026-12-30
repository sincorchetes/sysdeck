//! `sysdeck-notifyd`: shows the notifications of the programs (`org.freedesktop.Notifications`)
//! and the passing notices of volume, brightness and songs, on `sysdeck-wm`, which starts it.
//! See `docs/design/notifications.md`.

#![forbid(unsafe_code)]

mod bus;
mod notice;
mod owners;
mod paint;
mod screen;
mod songs;
mod store;

use std::process::ExitCode;

fn main() -> ExitCode {
    sysdeck_cli::plain_or_exit(
        "sysdeck-notifyd",
        "The notification service of the sysdeck window manager.",
    );
    match screen::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sysdeck-notifyd: {error}");
            ExitCode::FAILURE
        }
    }
}

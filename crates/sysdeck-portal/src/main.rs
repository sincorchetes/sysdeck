//! `xdg-desktop-portal-sysdeck`: the portal of `sysdeck-wm`. It asks the user, every time,
//! before the screen is shared. See `docs/design/screencast.md`.

#![forbid(unsafe_code)]

mod asking;
mod beat;
mod chooser;
mod listing;
mod oneshot;
mod screenshot;
mod service;
mod sessions;
mod sharer;
mod shot;
mod stream;
mod try_capture;

use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use futures_lite::future::block_on;
use sysdeck_core::locale::resolve_locale;
use wayland_client::Connection as Wayland;
use zbus::Connection;

use asking::Asking;
use beat::Beat;
use chooser::Chooser;
use listing::Listing;
use sharer::{Sharer, Unavailable};

rust_i18n::i18n!("locales", fallback = "en-US");

fn main() -> ExitCode {
    // The channel of pixels is the output of the program: taken before anything is printed.
    let _ = sysdeck_capture::PixelChannel::from_output();
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xdg-desktop-portal-sysdeck: {error}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1);
    match arguments.next() {
        Some(word) if word == "--try-capture" => {
            let file = arguments
                .next()
                .ok_or("--try-capture needs a file to write")?;
            try_capture::run(&PathBuf::from(file))
        }
        Some(other) => Err(format!("unknown argument {}", other.to_string_lossy()).into()),
        None => Ok(block_on(run())?),
    }
}

/// The sharer that asks the user, if the compositor lets this program see the screen and draw
/// a window; otherwise one that says no, so that no program is left waiting.
fn sharer() -> Arc<dyn Sharer> {
    match asking() {
        Ok(asking) => Arc::new(asking),
        Err(error) => {
            eprintln!("xdg-desktop-portal-sysdeck: the screen cannot be shared: {error}");
            Arc::new(Unavailable)
        }
    }
}

fn asking() -> Result<Asking, Box<dyn Error>> {
    // The compositor gives one connection, once: the capture and the window both use it.
    let connection = Wayland::connect_to_env()?;
    // The compositor must let this program see the screen: said now, not at the first share.
    let beat = Beat::start(&connection);
    // The threads that start now wait for answers of the compositor: until they are ready the
    // beat goes on, and then it rests until a window or a stream asks for it.
    let starting = beat.needed();
    let listing = Listing::start(&connection)?;
    let chooser = Chooser::start(connection.clone(), beat.clone())?;
    drop(starting);
    Ok(Asking::new(chooser, listing, connection, beat))
}

async fn run() -> zbus::Result<()> {
    let connection = Connection::session().await?;
    service::serve(&connection, sharer()).await?;
    // The connection answers on its own; this only keeps the program alive.
    std::future::pending::<()>().await;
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

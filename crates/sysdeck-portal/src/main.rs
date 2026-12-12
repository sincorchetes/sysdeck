//! `xdg-desktop-portal-sysdeck`: the portal of `sysdeck-wm`. It asks the user, every time,
//! before the screen is shared. See `docs/design/screencast.md`.

#![forbid(unsafe_code)]

mod capture;
mod service;
mod sessions;
mod sharer;
mod try_capture;

use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use futures_lite::future::block_on;
use zbus::Connection;

fn main() -> ExitCode {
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

async fn run() -> zbus::Result<()> {
    let connection = Connection::session().await?;
    service::serve(&connection, Arc::new(sharer::Unavailable)).await?;
    // The connection answers on its own; this only keeps the program alive.
    std::future::pending::<()>().await;
    Ok(())
}

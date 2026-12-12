//! `xdg-desktop-portal-sysdeck`: the portal of `sysdeck-wm`. It asks the user, every time,
//! before the screen is shared. See `docs/design/screencast.md`.

#![forbid(unsafe_code)]

mod service;
mod sessions;
mod sharer;

use std::process::ExitCode;
use std::sync::Arc;

use futures_lite::future::block_on;
use zbus::Connection;

fn main() -> ExitCode {
    match block_on(run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xdg-desktop-portal-sysdeck: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> zbus::Result<()> {
    let connection = Connection::session().await?;
    service::serve(&connection, Arc::new(sharer::Unavailable)).await?;
    // The connection answers on its own; this only keeps the program alive.
    std::future::pending::<()>().await;
    Ok(())
}

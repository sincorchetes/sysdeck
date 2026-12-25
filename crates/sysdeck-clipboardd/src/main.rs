//! `sysdeck-clipboardd`: the history of the clipboard of the session, in memory only. It follows
//! what is copied, keeps it within limits, and tells it to the programs of sysdeck where the
//! user acts and to nobody else. See `docs/design/clipboard.md`.

use std::{
    error::Error,
    sync::{Arc, Mutex},
};

use sysdeck_clipboardd::{
    history::History,
    lasting::keep_following,
    owners::{on_the_bus, start_probe},
    put::OnClipboard,
    service::{NAME, PATH, Service},
    settings::{OfUser, Settings, limits_of},
    watch,
};
use sysdeck_confine::{confine, say};
use sysdeck_core::hardening::keep_memory_private;
use sysdeck_owners::Probe;
use tokio::sync::Notify;
use zbus::Connection;

/// The runtime starts after the service has confined itself (`sysdeck-confine`): Landlock holds
/// back the thread that asks and the ones it makes afterwards, not those that already run. There
/// is no place left to write: the history is nowhere but in memory.
fn main() -> Result<(), Box<dyn Error>> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-clipboardd",
        "The clipboard history of the session, in memory only.",
    );
    keep_memory_private("sysdeck-clipboardd");
    // Before Landlock: the probe is outside the domain, which is what lets it read `/proc/<pid>/exe`.
    let probe = start_probe();
    eprintln!("sysdeck-clipboardd: {}", say(&confine(None), false));
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(probe))
}

async fn serve(probe: Arc<Probe>) -> Result<(), Box<dyn Error>> {
    let chosen = OfUser.current();
    if !chosen.enabled() {
        eprintln!("sysdeck-clipboardd: the history is turned off in the settings");
        return Ok(());
    }
    let mut start = History::new(limits_of(&chosen));
    start.set_paused(chosen.paused());
    let history = Arc::new(Mutex::new(start));
    let watched = history.clone();
    let quit = Arc::new(Notify::new());
    let lost = keep_following(move || watch::follow(watched), quit.clone());
    let session = Connection::session().await?;
    let service = Service::new(
        history,
        Arc::new(on_the_bus(session.clone(), probe)),
        Arc::new(OnClipboard),
    )
    .with_settings(Arc::new(OfUser), quit.clone());
    session.object_server().at(PATH, service).await?;
    session.request_name(NAME).await?;
    quit.notified().await;
    if lost.happened() {
        // A failure, so that the user manager starts the service again.
        return Err("the clipboard is no longer followed".into());
    }
    eprintln!("sysdeck-clipboardd: the history was turned off in the settings");
    Ok(())
}

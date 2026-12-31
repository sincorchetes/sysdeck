//! `sysdeck-clipboardd`: the history of the clipboard of the session, in memory only. It follows
//! what is copied, keeps it within limits, and tells it to the programs of sysdeck where the
//! user acts and to nobody else. See `docs/design/clipboard.md`.

use std::{
    error::Error,
    os::unix::net::UnixListener,
    sync::{Arc, Mutex},
};

use sysdeck_clipboardd::{
    history::History,
    lasting::keep_following,
    owners::start_probe,
    put::OnClipboard,
    service::{NAME, PATH, Service},
    settings::{OfUser, Settings, limits_of},
    watch,
};
use sysdeck_confine::confine_or_stop;
use sysdeck_core::{clipboard::PLACE, hardening::keep_memory_private};
use sysdeck_owners::{
    CameIn, OnlyAtTheDoor, Probe,
    door::{host::serve_owners, place::path_of},
};
use tokio::sync::Notify;

/// The runtime starts after the service has confined itself (`sysdeck-confine`): Landlock holds
/// back the thread that asks and the ones it makes afterwards, not those that already run. There
/// is no place left to write: the history is nowhere but in memory.
fn main() -> Result<(), Box<dyn Error>> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-clipboardd",
        "The clipboard history of the session, in memory only.",
    );
    keep_memory_private("sysdeck-clipboardd");
    // Before Landlock: the probe is outside the domain, which is what lets it read `/proc/<pid>/exe`,
    // and the socket of the door is made in its folder, where the service writes nothing afterwards.
    let probe = start_probe();
    let door = PLACE.open()?;
    eprintln!(
        "sysdeck-clipboardd: the owners come in at {}",
        path_of(&door).unwrap_or_default().display()
    );
    eprintln!("sysdeck-clipboardd: {}", confine_or_stop(None)?);
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(probe, door))
}

async fn serve(probe: Arc<Probe>, door: UnixListener) -> Result<(), Box<dyn Error>> {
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
    let session = sysdeck_serving::session().await?;
    let for_owners = {
        let (history, quit, session) = (history.clone(), quit.clone(), session.clone());
        move || {
            Service::new(history.clone(), Arc::new(CameIn), Arc::new(OnClipboard))
                .with_settings(Arc::new(OfUser), quit.clone())
                .heard_on(session.clone())
        }
    };
    tokio::spawn(serve_owners(
        door,
        probe,
        "sysdeck-clipboardd",
        PATH,
        for_owners,
    ));
    // On the bus every call is told that the owners come in at the door.
    let service = Service::new(history, Arc::new(OnlyAtTheDoor), Arc::new(OnClipboard));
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

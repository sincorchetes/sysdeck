//! `sysdeck-backup-watch`: how the system backups stand, for the user of the session. It asks the
//! service of the system for a summary (numbers, no name), tells the programs of sysdeck where the
//! user acts and nobody else, and tells the user when a backup fails or is late. See
//! `docs/design/backups.md`, "State and alarms".

use std::{
    env,
    error::Error,
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_backup_watch::{
    ask::OnBus as OnSystem,
    follow::{Follower, unix_now},
    notices::Notices,
    owners::{on_the_bus, start_probe},
    say::OnBus,
    service::{NAME, PATH, Published, Service, announce},
    settings::OfUser,
    told::{Store, state_folder},
};
use sysdeck_confine::{confine, say};
use sysdeck_core::{hardening::keep_memory_private, locale::resolve_locale};
use sysdeck_owners::Probe;
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::mpsc,
};
use zbus::Connection;

/// The runtime starts after the service has confined itself (`sysdeck-confine`): Landlock holds back
/// the thread that asks and the ones it makes afterwards, not those that already run.
fn main() -> Result<(), Box<dyn Error>> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-backup-watch",
        "Tells the user how the backups are doing.",
    );
    keep_memory_private("sysdeck-backup-watch");
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    let folder = state_folder(env::var_os("XDG_STATE_HOME"), env::var_os("HOME"))
        .ok_or("there is no folder of the state of the user")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    // Before Landlock: the probe is outside the domain, which is what lets it read `/proc/<pid>/exe`.
    let probe = start_probe();
    eprintln!(
        "sysdeck-backup-watch: {}",
        say(&confine(Some(&folder)), true)
    );
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(probe, folder))
}

async fn serve(probe: Arc<Probe>, folder: PathBuf) -> Result<(), Box<dyn Error>> {
    let published = Arc::new(Mutex::new(Published::default()));
    let session = Connection::session().await?;
    let service = Service::new(
        published.clone(),
        Arc::new(on_the_bus(session.clone(), probe)),
    );
    session.object_server().at(PATH, service).await?;
    session.request_name(NAME).await?;
    let (changes, changed) = mpsc::unbounded_channel();
    tokio::spawn(announce(session.clone(), changed));
    let store = Store::in_folder(&folder);
    let told = store.load();
    let mut follower = Follower {
        asks: Arc::new(OnSystem::system()),
        published,
        changes,
        say: Arc::new(OnBus(session.clone())),
        settings: Arc::new(OfUser),
        store,
        notices: Notices::default(),
        told,
    };
    let mut terminate = signal(SignalKind::terminate())?;
    let following = async {
        loop {
            let wait = follower.step(unix_now()).await;
            tokio::time::sleep(wait).await;
        }
    };
    tokio::select! {
        () = following => {}
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    Ok(())
}

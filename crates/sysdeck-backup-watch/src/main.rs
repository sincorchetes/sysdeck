//! `sysdeck-backup-watch`: how the system backups stand, for the user of the session. It asks the
//! service of the system for a summary (numbers, no name), tells the programs of sysdeck where the
//! user acts, at its door, and nobody else, and tells the user when a backup fails or is late. See
//! `docs/design/backups.md`, "State and alarms".

use std::{
    env,
    error::Error,
    fs,
    os::unix::{fs::DirBuilderExt, net::UnixListener},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_backup_watch::{
    ask::OnBus as OnSystem,
    follow::{Follower, unix_now},
    notices::Notices,
    owners::start_probe,
    say::OnBus,
    service::{NAME, PATH, Published, Service, announce},
    settings::OfUser,
    told::{Store, state_folder},
};
use sysdeck_confine::confine_or_stop;
use sysdeck_core::{backup_watch::PLACE, hardening::keep_memory_private, locale::resolve_locale};
use sysdeck_owners::{
    CameIn, OnlyAtTheDoor, Probe,
    door::{host::serve_owners, place::path_of},
};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::mpsc,
};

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
    // Before Landlock: the probe is outside the domain, which is what lets it read `/proc/<pid>/exe`,
    // and the socket of the door is made in its folder, where the service writes nothing afterwards.
    let probe = start_probe();
    let door = PLACE.open()?;
    eprintln!(
        "sysdeck-backup-watch: the owners come in at {}",
        path_of(&door).unwrap_or_default().display()
    );
    eprintln!("sysdeck-backup-watch: {}", confine_or_stop(Some(&folder))?);
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(probe, door, folder))
}

async fn serve(
    probe: Arc<Probe>,
    door: UnixListener,
    folder: PathBuf,
) -> Result<(), Box<dyn Error>> {
    let published = Arc::new(Mutex::new(Published::default()));
    let session = sysdeck_serving::session().await?;
    let at_the_door = published.clone();
    tokio::spawn(serve_owners(
        door,
        probe,
        "sysdeck-backup-watch",
        PATH,
        move || Service::new(at_the_door.clone(), Arc::new(CameIn)),
    ));
    // On the bus every call is told that the owners come in at the door.
    let service = Service::new(published.clone(), Arc::new(OnlyAtTheDoor));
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

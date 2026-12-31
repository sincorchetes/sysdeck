//! `sysdeck-printingd`: what is going on in CUPS for the user of the session, in memory only. It
//! reads the printers and the jobs of the user over IPP, follows cupsd by its notifier and by
//! the clock, and tells the programs of sysdeck where the user acts, at its door, and nobody
//! else. See `docs/design/printing.md`.

use std::{
    env,
    error::Error,
    os::unix::net::UnixListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_confine::confine_or_stop;
use sysdeck_core::{
    hardening::keep_memory_private, locale::resolve_locale, printing_service::PLACE,
};
use sysdeck_owners::{
    CameIn, OnlyAtTheDoor, Probe,
    door::{host::serve_owners, place::path_of},
};
use sysdeck_printingd::{
    cups::{Cups, OnCups},
    follow::{self, Pace, fan_out},
    notifier,
    owners::start_probe,
    say::{self, OnBus},
    service::{NAME, PATH, Service, announce},
    settings::{Choices, OfUser},
    state::State,
    subscribe::{self, Lease},
};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::{Notify, mpsc},
};

/// The runtime starts after the service has confined itself (`sysdeck-confine`): Landlock holds
/// back the thread that asks and the ones it makes afterwards, not those that already run. There
/// is no place left to write: the state is nowhere but in memory.
fn main() -> Result<(), Box<dyn Error>> {
    sysdeck_cli::plain_or_exit("sysdeck-printingd", "The printing service of the session.");
    keep_memory_private("sysdeck-printingd");
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
    // Before Landlock: the probe is outside the domain, which is what lets it read `/proc/<pid>/exe`,
    // and the socket of the door is made in its folder, where the service writes nothing afterwards.
    let probe = start_probe();
    let door = PLACE.open()?;
    eprintln!(
        "sysdeck-printingd: the owners come in at {}",
        path_of(&door).unwrap_or_default().display()
    );
    eprintln!("sysdeck-printingd: {}", confine_or_stop(None)?);
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(probe, door))
}

async fn serve(probe: Arc<Probe>, door: UnixListener) -> Result<(), Box<dyn Error>> {
    let user = env::var("USER")
        .or_else(|_| env::var("LOGNAME"))
        .unwrap_or_default();
    let cups: Arc<dyn Cups> = Arc::new(OnCups::local());
    let choices = Choices::new(Arc::new(OfUser));
    let state = Arc::new(Mutex::new(State::default()));
    let wake = Arc::new(Notify::new());
    let session = sysdeck_serving::session().await?;
    // On the bus every call is told that the owners come in at the door.
    let service = Service::new(
        state.clone(),
        Arc::new(OnlyAtTheDoor),
        cups.clone(),
        user.clone(),
        wake.clone(),
        tokio::runtime::Handle::current(),
        choices.clone(),
    );
    let for_owners = service.told_by(Arc::new(CameIn));
    tokio::spawn(serve_owners(
        door,
        probe,
        "sysdeck-printingd",
        PATH,
        move || for_owners.told_by(Arc::new(CameIn)),
    ));
    session.object_server().at(PATH, service).await?;
    session.request_name(NAME).await?;

    let (changes, followed) = mpsc::unbounded_channel();
    let (to_the_bus, for_the_bus) = mpsc::unbounded_channel();
    let (to_the_user, for_the_user) = mpsc::unbounded_channel();
    tokio::spawn(fan_out(followed, vec![to_the_bus, to_the_user]));
    tokio::spawn(announce(session.clone(), for_the_bus));
    tokio::spawn(say::run(
        state.clone(),
        for_the_user,
        Arc::new(OnBus(session.clone())),
        choices.titles(),
    ));
    let current = subscribe::Current::default();
    tokio::spawn(subscribe::keep(
        cups.clone(),
        Lease::default(),
        current.clone(),
    ));
    let listening = wake.clone();
    tokio::spawn(async move {
        if let Err(error) = notifier::listen(listening).await {
            eprintln!("sysdeck-printingd: the notifier of CUPS is not heard: {error}");
        }
    });
    let following = follow::run(cups.clone(), user, state, wake, changes, Pace::default());
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::select! {
        () = following => {}
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    // Without waiting for a cupsd that may be gone: the lease ends the subscription anyway.
    let _ = tokio::time::timeout(Duration::from_secs(2), subscribe::cancel(cups, &current)).await;
    Ok(())
}

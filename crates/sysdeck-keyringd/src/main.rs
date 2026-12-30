use std::{path::PathBuf, sync::Arc};

use sysdeck_confine::confine_or_stop;
use sysdeck_core::hardening::keep_memory_private;
use sysdeck_keyringd::{
    agent::{self, Agent},
    cli,
    config::{idle_limit, secret_service_enabled, vault_folder},
    owners, peer,
    prompt::{Desk, Identity, Installed, OnTheBus, Prompter, Remembered},
    secret_service::{self, Claim},
    service::{NAME, PATH, Service, ask_to_lock, unsaved::Unsaved},
    shared::Shared,
    state::State,
    triggers::{follow_idle, follow_logind},
};
use sysdeck_owners::Probe;
use zbus::Connection;

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
}

/// The runtime starts after the service has confined itself (`sysdeck-confine`): Landlock holds back the
/// thread that asks and the ones it makes afterwards, not those that already run.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if cli::from_env() == cli::Command::Lock {
        return runtime()?
            .block_on(async { Ok(ask_to_lock(&Connection::session().await?).await?) });
    }
    keep_memory_private("sysdeck-keyringd");
    // Before Landlock: the probe is outside the domain, which is what lets it read `/proc/<pid>/exe`.
    let probe = owners::start_probe();
    let programs = owners::start_program_probe();
    let folder = vault_folder(
        variable("STATE_DIRECTORY"),
        variable("XDG_STATE_HOME"),
        variable("HOME"),
    )
    .ok_or("no folder for the vault: HOME is not set")?;
    let limit = idle_limit(
        std::env::var("SYSDECK_KEYRING_IDLE_MINUTES")
            .ok()
            .as_deref(),
    );
    let state =
        State::in_folder(&folder).map_err(|error| format!("the vault folder: {error:?}"))?;
    eprintln!("sysdeck-keyringd: {}", confine_or_stop(Some(&folder))?);
    runtime()?.block_on(serve(state, limit, probe, programs))
}

async fn serve(
    state: State,
    limit: Option<std::time::Duration>,
    probe: Arc<Probe>,
    programs: Arc<Probe>,
) -> Result<(), Box<dyn std::error::Error>> {
    let shared = Arc::new(Shared::new(state, limit));
    // Its object server listens before a message is read: the call that starts this service
    // through the bus is here as soon as the name is ours.
    let session = sysdeck_serving::session().await?;
    if !peer::can_tell(&peer::own_map(), probe.is_through_socket()) {
        eprintln!(
            "sysdeck-keyringd: this sandbox cannot tell the programs of the user apart: every \
             call that needs an owner will be refused (see packaging/user/sysdeck-keyringd.service.in)"
        );
    }
    // The same owners, told by the same probe, for both interfaces: the one that is kept apart is
    // not a way round them.
    let owners = Arc::new(owners::on_the_bus(session.clone(), probe));
    let prompter = told_prompter(&session, programs.clone()).await?;
    let server = session.object_server();
    let service = Service::new(shared.clone(), owners.clone()).with_prompter(prompter.clone());
    server.at(PATH, service).await?;
    server
        .at(PATH, Unsaved::new(shared.clone(), owners))
        .await?;
    session.request_name(NAME).await?;
    tokio::spawn(follow_idle(shared.clone(), session.clone()));
    if secret_service_enabled(
        std::env::var("SYSDECK_KEYRING_SECRET_SERVICE")
            .ok()
            .as_deref(),
    ) {
        serve_secret_service(&shared, &session, programs, prompter.clone()).await;
    }
    match sysdeck_serving::system().await {
        Ok(system) => {
            serve_networkmanager(&shared, &session, &system, prompter).await;
            if let Err(error) =
                follow_logind(shared, session, system, rustix::process::getuid().as_raw()).await
            {
                eprintln!(
                    "sysdeck-keyringd: the lock of the session is no longer followed: {error}"
                );
            }
        }
        Err(error) => {
            eprintln!("sysdeck-keyringd: the lock of the session is not followed: {error}")
        }
    }
    // The time it sits unused still locks it, so the service stays.
    std::future::pending::<()>().await;
    Ok(())
}

/// The prompter that every question goes to: the connection that the probe of programs tells to
/// be the installed `sysdeck-keyring-prompt`, and no other (audit of 2026-12-30, S-05). The desk
/// where it says that it is there, before nobody can read which program it is, is served first.
async fn told_prompter(
    session: &Connection,
    programs: Arc<Probe>,
) -> Result<Arc<dyn Prompter>, Box<dyn std::error::Error>> {
    let identity: Arc<dyn Identity> =
        Arc::new(Remembered::new(Installed::new(session.clone(), programs)));
    session
        .object_server()
        .at(PATH, Desk::new(identity.clone()))
        .await?;
    Ok(Arc::new(OnTheBus::telling(session.clone(), identity)))
}

/// The Secret Service, if the user turned it on: served only if nobody else has the name, and
/// said in one line either way.
async fn serve_secret_service(
    shared: &Arc<Shared>,
    session: &Connection,
    programs: Arc<Probe>,
    prompter: Arc<dyn Prompter>,
) {
    if !peer::can_tell(&peer::own_map(), programs.is_through_socket()) {
        eprintln!(
            "sysdeck-keyringd: the Secret Service is not served: this sandbox cannot tell the \
             programs of the user apart (use packaging/user/sysdeck-keyringd-secret-service.conf)"
        );
        return;
    }
    let peers = Arc::new(peer::OnTheBus::new(session.clone(), programs));
    match secret_service::serve(session, shared.clone(), prompter, peers).await {
        Ok(Claim::Served) => eprintln!("sysdeck-keyringd: the Secret Service is served"),
        Ok(Claim::Taken) => {
            eprintln!("sysdeck-keyringd: another program has org.freedesktop.secrets: not served")
        }
        Err(error) => eprintln!("sysdeck-keyringd: the Secret Service is not served: {error}"),
    }
}

/// The agent of NetworkManager: served on the system bus and told to NetworkManager whenever it
/// is there. A failure is said and the rest goes on.
async fn serve_networkmanager(
    shared: &Arc<Shared>,
    session: &Connection,
    system: &Connection,
    prompter: Arc<dyn Prompter>,
) {
    let agent = Agent::new(shared.clone(), prompter, session.clone());
    if let Err(error) = agent::serve(system, agent).await {
        eprintln!("sysdeck-keyringd: the agent of NetworkManager is not served: {error}");
        return;
    }
    let system = system.clone();
    tokio::spawn(async move {
        if let Err(error) = agent::keep_registered(&system).await {
            eprintln!("sysdeck-keyringd: the agent of NetworkManager is no longer told: {error}");
        }
    });
}

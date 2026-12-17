use std::{path::PathBuf, sync::Arc};

use sysdeck_keyringd::{
    config::{idle_limit, vault_folder},
    harden::harden,
    service::{NAME, PATH, Service, ask_to_lock},
    shared::Shared,
    state::State,
    triggers::{follow_idle, follow_logind},
};
use zbus::Connection;

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("lock") {
        return Ok(ask_to_lock(&Connection::session().await?).await?);
    }
    if let Err(error) = harden() {
        eprintln!("sysdeck-keyringd: the memory is not protected as it should be: {error}");
    }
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
    let shared = Arc::new(Shared::new(state, limit));
    let session = Connection::session().await?;
    session
        .object_server()
        .at(PATH, Service::new(shared.clone()))
        .await?;
    session.request_name(NAME).await?;
    tokio::spawn(follow_idle(shared.clone(), session.clone()));
    match Connection::system().await {
        Ok(system) => {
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

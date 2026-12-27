//! The secret agent of NetworkManager: the passwords of Wi-Fi and VPN connections kept in the
//! vault instead of in a file that root can read. NetworkManager asks agents for the secrets
//! of a connection that says they are **owned by an agent** (`psk-flags=1` and the like), and
//! tells them to keep what it was given and to forget it when the connection goes
//! (`docs/design/keyring.md`, "The Wi-Fi and VPN passwords of NetworkManager").
//!
//! What is kept is found by the UUID of the connection and the name of the setting. What is
//! not kept is answered with "no secrets", so that the next agent (the panels of the dashboard
//! ask the user) gets its turn.

use std::sync::Arc;

use sysdeck_core::{
    dbus::owner::{Refused, require_owner},
    secrets::fields::{self, Settings},
};
use zbus::{Connection, ObjectPath, fdo, interface, message::Header};

use crate::{
    prompt::{self, Prompter},
    service::announce,
    shared::{Shared, unix_now},
};
use settings::{collect, keep, name_of, unkeep, uuid_of};

mod register;
mod settings;

pub use register::keep_registered;

/// The name NetworkManager holds on the system bus.
pub const NETWORKMANAGER: &str = "org.freedesktop.NetworkManager";
/// Where NetworkManager looks for an agent.
pub const PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
/// How NetworkManager tells this agent from the others of the session.
pub const IDENTIFIER: &str = "org.sysdeck.keyring";

/// The flags of a request. Without the first nobody is asked; with the second what was kept is
/// no use, since NetworkManager says it was wrong.
const ALLOW_INTERACTION: u32 = 0x1;
const REQUEST_NEW: u32 = 0x2;

/// The errors NetworkManager understands from a secret agent.
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent.Error")]
pub enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoSecrets(String),
    UserCanceled(String),
}

fn no_secrets(why: &str) -> AgentError {
    AgentError::NoSecrets(why.into())
}

/// The agent is on the system bus, where every user of the machine has a connection: it answers
/// the connection that holds the name of NetworkManager now, and nobody else. That only
/// NetworkManager reaches an agent is otherwise left to the policy of the bus that
/// NetworkManager installs, which is not ours to count on.
async fn only_networkmanager(system: &Connection, header: &Header<'_>) -> Result<(), AgentError> {
    require_owner(system, header.sender(), NETWORKMANAGER)
        .await
        .map_err(|Refused(why)| {
            eprintln!("sysdeck-keyringd: the agent of NetworkManager was called and {why}");
            AgentError::ZBus(fdo::Error::AccessDenied(why).into())
        })
}

pub struct Agent {
    shared: Arc<Shared>,
    prompter: Arc<dyn Prompter>,
    /// The session bus, to say the keyring was opened.
    session: Connection,
}

impl Agent {
    pub fn new(shared: Arc<Shared>, prompter: Arc<dyn Prompter>, session: Connection) -> Self {
        Self {
            shared,
            prompter,
            session,
        }
    }

    /// Makes sure the vault is open, asking the user if it is locked and `ask` allows it.
    /// `Ok(false)` if there is no vault (nobody asked for a keyring: nothing is kept, and
    /// nobody is bothered) or it cannot be opened without bothering the user.
    async fn opened(&self, ask: bool) -> Result<bool, AgentError> {
        let (exists, open) = self
            .shared
            .with(|state, _| (state.exists(), state.is_unlocked()));
        if !exists {
            return Ok(false);
        }
        if open {
            return Ok(true);
        }
        if !ask {
            return Ok(false);
        }
        match prompt::unlock(&self.shared, self.prompter.as_ref()).await {
            Ok(changed) => {
                if changed {
                    self.shared.woke.notify_one();
                    announce(&self.session, "Unlocked").await;
                }
                Ok(true)
            }
            Err(prompt::Refused::NoPrompter) => Ok(false),
            Err(_) => Err(AgentError::UserCanceled(
                "the keyring was not opened".into(),
            )),
        }
    }

    /// The secrets kept for the setting, in the form NetworkManager wants.
    fn answer(&self, uuid: &str, setting: &str, hints: &[String]) -> Option<Settings> {
        let kept = self
            .shared
            .with(|state, now| state.network_find(uuid, setting, now))
            .ok()??;
        let kept = unkeep(&kept);
        let wanted: Vec<String> = fields::fields(setting, hints)
            .into_iter()
            .filter(|name| kept.contains_key(name))
            .collect();
        // A VPN plugin may want what the hints do not name: it gets all that is kept.
        let names: Vec<String> = if wanted.is_empty() || setting == "vpn" {
            kept.keys().cloned().collect()
        } else {
            wanted
        };
        let values: Vec<String> = names.iter().map(|name| kept[name].to_string()).collect();
        (!names.is_empty()).then(|| fields::reply(setting, &names, values))
    }
}

#[interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Agent {
    // The signature is NetworkManager's, and the bus adds who calls.
    #[allow(clippy::too_many_arguments)]
    async fn get_secrets(
        &self,
        connection: Settings,
        _connection_path: ObjectPath<'_>,
        setting_name: String,
        hints: Vec<String>,
        flags: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] system: &Connection,
    ) -> Result<Settings, AgentError> {
        only_networkmanager(system, &header).await?;
        let uuid = uuid_of(&connection).ok_or_else(|| no_secrets("no connection"))?;
        if !fields::supported(&setting_name) {
            return Err(no_secrets("not a setting kept here"));
        }
        eprintln!("sysdeck-keyringd: NetworkManager asks for {setting_name} of {uuid}");
        if flags & REQUEST_NEW != 0 {
            return Err(no_secrets("what is kept was not right"));
        }
        if !self.opened(flags & ALLOW_INTERACTION != 0).await? {
            return Err(no_secrets("the keyring is not open"));
        }
        self.answer(&uuid, &setting_name, &hints)
            .ok_or_else(|| no_secrets("nothing kept"))
    }

    /// Nothing is waited for here that could be given up on: the question to the user is the
    /// prompter's, and it ends when the user answers.
    fn cancel_get_secrets(&self, _connection_path: ObjectPath<'_>, _setting_name: String) {}

    /// Keeps the secrets NetworkManager hands over, if the keyring is there and can be opened.
    async fn save_secrets(
        &self,
        connection: Settings,
        _connection_path: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] system: &Connection,
    ) -> Result<(), AgentError> {
        only_networkmanager(system, &header).await?;
        let Some(uuid) = uuid_of(&connection) else {
            return Ok(());
        };
        let secrets = collect(&connection);
        if secrets.is_empty() || !self.opened(true).await.unwrap_or(false) {
            return Ok(());
        }
        let connection_name = name_of(&connection);
        for (setting, held) in secrets {
            eprintln!("sysdeck-keyringd: NetworkManager keeps {setting} of {uuid}");
            let text = keep(&held);
            let name = connection_name.clone();
            let (uuid, setting) = (uuid.clone(), setting.clone());
            let stored = self.shared.with(|state, now| {
                state.network_put(&uuid, &setting, &name, text, unix_now(), now)
            });
            if let Err(error) = stored {
                eprintln!("sysdeck-keyringd: {setting} of {uuid} was not kept: {error:?}");
            }
        }
        Ok(())
    }

    /// Forgets what is kept for the connection, if the keyring is there and can be opened.
    async fn delete_secrets(
        &self,
        connection: Settings,
        _connection_path: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] system: &Connection,
    ) -> Result<(), AgentError> {
        only_networkmanager(system, &header).await?;
        let Some(uuid) = uuid_of(&connection) else {
            return Ok(());
        };
        if !self.opened(true).await.unwrap_or(false) {
            return Ok(());
        }
        eprintln!("sysdeck-keyringd: NetworkManager forgets the secrets of {uuid}");
        if let Err(error) = self
            .shared
            .with(|state, now| state.network_delete(&uuid, now))
        {
            eprintln!("sysdeck-keyringd: the secrets of {uuid} were not forgotten: {error:?}");
        }
        Ok(())
    }
}

/// Serves the agent on the system bus.
pub async fn serve(system: &Connection, agent: Agent) -> zbus::Result<()> {
    system.object_server().at(PATH, agent).await?;
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ask_tests;

#[cfg(test)]
mod caller_tests;

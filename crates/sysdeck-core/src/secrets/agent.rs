//! The object NetworkManager calls when a connection needs a secret.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use std::{collections::HashMap, path::PathBuf};

use tokio::sync::mpsc;
use zbus::{Connection, ObjectPath, fdo, interface, message::Header};

use super::{
    Question, SERVICE,
    dialog::{self, Request},
    fields::{self, Settings},
};
use crate::dbus::owner::{Refused, require_owner};

/// The flag that says the user may be asked. Without it nobody is asked.
const ALLOW_INTERACTION: u32 = 0x1;
/// Longest name of a connection kept.
const MAX_NAME: usize = 64;
/// Most login windows of plugins open at once, as many as the questions that may wait.
pub(super) const MOST_DIALOGS: usize = 4;

/// The errors NetworkManager understands from a secret agent.
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent.Error")]
pub enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoSecrets(String),
    UserCanceled(String),
}

fn no_secrets() -> AgentError {
    AgentError::NoSecrets("nothing to ask".into())
}

/// The agent is served on the system bus, where every user of the machine has a connection: it
/// answers the connection that holds the name of NetworkManager now, and nobody else, as the
/// agent of the keyring does. The policy of the bus that NetworkManager installs is not ours
/// to count on.
async fn only_networkmanager(system: &Connection, header: &Header<'_>) -> Result<(), AgentError> {
    require_owner(system, header.sender(), SERVICE)
        .await
        .map_err(|Refused(why)| {
            eprintln!("sysdeck: the secret agent of NetworkManager was called and {why}");
            AgentError::ZBus(fdo::Error::AccessDenied(why).into())
        })
}

/// A place taken among the login windows open at once, given back when it is dropped.
struct Opened<'a>(&'a AtomicUsize);

impl<'a> Opened<'a> {
    /// A place, if there is one left.
    fn take(open: &'a AtomicUsize) -> Option<Self> {
        open.try_update(Ordering::SeqCst, Ordering::SeqCst, |now| {
            (now < MOST_DIALOGS).then(|| now.saturating_add(1))
        })
        .ok()
        .map(|_| Self(open))
    }
}

impl Drop for Opened<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A question that has been sent and not answered yet, so a cancellation finds it.
struct Pending {
    path: String,
    setting: String,
    cancelled: Arc<AtomicBool>,
}

pub struct Agent {
    questions: mpsc::Sender<Question>,
    pending: Mutex<Vec<Pending>>,
    /// Where the plugins of VPN say where their login window is.
    plugin_dirs: Vec<PathBuf>,
    /// Who must own the file of a plugin: root.
    plugin_owner: u32,
    /// How many login windows of plugins are open now.
    dialogs: AtomicUsize,
}

impl Agent {
    pub fn new(questions: mpsc::Sender<Question>) -> Self {
        Self {
            questions,
            pending: Mutex::new(Vec::new()),
            dialogs: AtomicUsize::new(0),
            plugin_dirs: dialog::PLUGIN_DIRS.iter().map(PathBuf::from).collect(),
            plugin_owner: 0,
        }
    }

    #[cfg(test)]
    pub fn with_plugins(mut self, dirs: Vec<PathBuf>, owner: u32) -> Self {
        self.plugin_dirs = dirs;
        self.plugin_owner = owner;
        self
    }

    /// The login window of the plugin, for a VPN whose login is not a password. `None` when the
    /// plugin is not one of those, so it is asked as always.
    async fn log_in(&self, connection: &Settings) -> Option<Result<Settings, AgentError>> {
        let vpn = connection.get("vpn")?;
        let service = vpn.get("service-type")?.downcast_ref::<&str>().ok()?;
        let program = dialog::find_owned_by(&self.plugin_dirs, service, self.plugin_owner)?;
        let uuid = connection
            .get("connection")?
            .get("uuid")?
            .downcast_ref::<&str>()
            .ok()?;
        let request = Request {
            uuid: uuid
                .chars()
                .filter(|c| c.is_ascii_hexdigit() || *c == '-')
                .take(36)
                .collect(),
            id: name_of(connection),
            service: service.to_owned(),
            data: strings(vpn.get("data")),
            secrets: strings(vpn.get("secrets")),
        };
        // Each window is a process and a thread for up to `WAIT`: one more than the bound is
        // not started, and NetworkManager is told there are no secrets.
        let Some(_opened) = Opened::take(&self.dialogs) else {
            eprintln!("sysdeck: a login window of a VPN was not opened: {MOST_DIALOGS} are open");
            return Some(Err(no_secrets()));
        };
        let said = dialog::ask(program, request, dialog::WAIT).await;
        Some(match said {
            Ok(pairs) => {
                let (keys, values): (Vec<String>, Vec<String>) = pairs.into_iter().unzip();
                Ok(fields::reply("vpn", &keys, values))
            }
            Err(reason) => Err(AgentError::UserCanceled(reason)),
        })
    }

    fn track(&self, path: &str, setting: &str, cancelled: &Arc<AtomicBool>) {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Pending {
                path: path.to_owned(),
                setting: setting.to_owned(),
                cancelled: cancelled.clone(),
            });
    }

    fn forget(&self, cancelled: &Arc<AtomicBool>) {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|p| !Arc::ptr_eq(&p.cancelled, cancelled));
    }
}

/// A map of text to text out of a setting, or nothing.
fn strings(value: Option<&zbus::OwnedVariant>) -> HashMap<String, String> {
    value
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| HashMap::<String, String>::try_from(v).ok())
        .unwrap_or_default()
}

/// The name of the connection, from the settings NetworkManager sent, cleaned.
fn name_of(connection: &Settings) -> String {
    let id = connection
        .get("connection")
        .and_then(|section| section.get("id"))
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .unwrap_or("");
    id.chars()
        .take(MAX_NAME)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Agent {
    // The signature is NetworkManager's, and the bus adds who calls.
    #[allow(clippy::too_many_arguments)]
    async fn get_secrets(
        &self,
        connection: Settings,
        connection_path: ObjectPath<'_>,
        setting_name: String,
        hints: Vec<String>,
        flags: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] system: &Connection,
    ) -> Result<Settings, AgentError> {
        only_networkmanager(system, &header).await?;
        if flags & ALLOW_INTERACTION == 0 || !fields::supported(&setting_name) {
            return Err(no_secrets());
        }
        if setting_name == "vpn"
            && let Some(login) = self.log_in(&connection).await
        {
            return login;
        }
        let keys = fields::fields(&setting_name, &hints);
        if keys.is_empty() {
            return Err(no_secrets());
        }
        let (question, answer) = Question::new(
            name_of(&connection),
            setting_name.clone(),
            fields::message(&hints),
            keys.clone(),
        );
        let cancelled = question.cancelled.clone();
        self.track(connection_path.as_str(), &setting_name, &cancelled);
        if self.questions.try_send(question).is_err() {
            self.forget(&cancelled);
            return Err(no_secrets());
        }
        let answer = answer.await;
        self.forget(&cancelled);
        match answer {
            // What goes on the bus is a copy that the bus library makes and nobody wipes: this
            // is where the secrets stop being ours to wipe.
            Ok(Some(values)) => {
                let given = values.iter().map(|v| v.expose().to_owned()).collect();
                Ok(fields::reply(&setting_name, &keys, given))
            }
            _ => Err(AgentError::UserCanceled("not given".into())),
        }
    }

    /// NetworkManager gave up on a request: what is shown for it can go.
    async fn cancel_get_secrets(
        &self,
        connection_path: ObjectPath<'_>,
        setting_name: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] system: &Connection,
    ) -> Result<(), AgentError> {
        only_networkmanager(system, &header).await?;
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for p in pending.iter() {
            if p.path == connection_path.as_str() && p.setting == setting_name {
                p.cancelled.store(true, Ordering::SeqCst);
            }
        }
        Ok(())
    }

    // Saving and deleting do nothing and tell nothing, so there is no caller to check.

    /// Nothing is kept by this agent, so there is nothing to save.
    fn save_secrets(&self, _connection: Settings, _connection_path: ObjectPath<'_>) {}

    /// Nothing is kept by this agent, so there is nothing to delete.
    fn delete_secrets(&self, _connection: Settings, _connection_path: ObjectPath<'_>) {}
}

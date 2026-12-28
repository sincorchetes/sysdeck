//! The object NetworkManager calls when a connection needs a secret.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use std::{collections::HashMap, path::PathBuf};

use tokio::sync::mpsc;
use zbus::{ObjectPath, interface};

use super::{
    Question,
    dialog::{self, Request},
    fields::{self, Settings},
};

/// The flag that says the user may be asked. Without it nobody is asked.
const ALLOW_INTERACTION: u32 = 0x1;
/// Longest name of a connection kept.
const MAX_NAME: usize = 64;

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
}

impl Agent {
    pub fn new(questions: mpsc::Sender<Question>) -> Self {
        Self {
            questions,
            pending: Mutex::new(Vec::new()),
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
    async fn get_secrets(
        &self,
        connection: Settings,
        connection_path: ObjectPath<'_>,
        setting_name: String,
        hints: Vec<String>,
        flags: u32,
    ) -> Result<Settings, AgentError> {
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
    fn cancel_get_secrets(&self, connection_path: ObjectPath<'_>, setting_name: String) {
        let pending = self
            .pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for p in pending.iter() {
            if p.path == connection_path.as_str() && p.setting == setting_name {
                p.cancelled.store(true, Ordering::SeqCst);
            }
        }
    }

    /// Nothing is kept by this agent, so there is nothing to save.
    fn save_secrets(&self, _connection: Settings, _connection_path: ObjectPath<'_>) {}

    /// Nothing is kept by this agent, so there is nothing to delete.
    fn delete_secrets(&self, _connection: Settings, _connection_path: ObjectPath<'_>) {}
}

//! The object NetworkManager calls when a connection needs a secret.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::mpsc;
use zbus::{ObjectPath, interface};

use super::{
    Question,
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
}

impl Agent {
    pub fn new(questions: mpsc::Sender<Question>) -> Self {
        Self {
            questions,
            pending: Mutex::new(Vec::new()),
        }
    }

    fn track(&self, path: &str, setting: &str, cancelled: &Arc<AtomicBool>) {
        self.pending.lock().unwrap().push(Pending {
            path: path.to_owned(),
            setting: setting.to_owned(),
            cancelled: cancelled.clone(),
        });
    }

    fn forget(&self, cancelled: &Arc<AtomicBool>) {
        self.pending
            .lock()
            .unwrap()
            .retain(|p| !Arc::ptr_eq(&p.cancelled, cancelled));
    }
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
            Ok(Some(values)) => Ok(fields::reply(&setting_name, &keys, values)),
            _ => Err(AgentError::UserCanceled("not given".into())),
        }
    }

    /// NetworkManager gave up on a request: what is shown for it can go.
    fn cancel_get_secrets(&self, connection_path: ObjectPath<'_>, setting_name: String) {
        let pending = self.pending.lock().unwrap();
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

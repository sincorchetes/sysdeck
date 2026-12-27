//! The secret agent of NetworkManager: how a connection that needs a password gets it.
//!
//! When NetworkManager brings up a connection whose passwords it does not keep (a VPN
//! that asks each time, a WiFi key that belongs to the session), it asks the agents of
//! the user's session. This is that agent: it turns each request into a [`Question`] for
//! the program to show, and the answer into what NetworkManager expects. It stores
//! nothing, so what NetworkManager asks it to save or delete is acknowledged and ignored.
//!
//! Everything NetworkManager sends is untrusted: names are cleaned and every list and
//! value is bounded before it is kept.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::{mpsc, oneshot};
use zbus::{Connection, Proxy};

use crate::typed::Typed;

mod agent;
pub mod dialog;
pub mod fields;

pub use fields::{MAX_FIELDS, MAX_VALUE};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
const MANAGER: &str = "org.freedesktop.NetworkManager.AgentManager";
/// Where the agent is served: NetworkManager only talks to an agent at this path.
pub const PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
/// How NetworkManager tells this agent from others in the session.
pub const IDENTIFIER: &str = "org.sysdeck.secrets";
/// The agent can take the hints a VPN plugin sends along with its request.
const CAPABILITY_VPN_HINTS: u32 = 1;

/// A password (or several) that NetworkManager needs from the user.
pub struct Question {
    /// The name of the connection, cleaned, for the user to know what it is for.
    pub connection: String,
    /// The section of the profile the secrets belong to (`vpn`, `802-11-wireless-security`).
    pub setting: String,
    /// What the plugin says to the user, if it says anything.
    pub message: Option<String>,
    /// What is asked, in order: the name of each secret.
    pub fields: Vec<String>,
    cancelled: Arc<AtomicBool>,
    reply: oneshot::Sender<Option<Vec<Typed>>>,
}

impl std::fmt::Debug for Question {
    /// What is asked, never what is answered.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Question")
            .field("connection", &self.connection)
            .field("setting", &self.setting)
            .field("fields", &self.fields)
            .finish_non_exhaustive()
    }
}

impl Question {
    /// A question, and where its answer arrives: the values in the order of `fields`, or
    /// `None` when the user did not want to give them.
    pub fn new(
        connection: String,
        setting: String,
        message: Option<String>,
        fields: Vec<String>,
    ) -> (Self, oneshot::Receiver<Option<Vec<Typed>>>) {
        let (reply, answer) = oneshot::channel();
        let question = Self {
            connection,
            setting,
            message,
            fields,
            cancelled: Arc::new(AtomicBool::new(false)),
            reply,
        };
        (question, answer)
    }

    /// NetworkManager gave up on it: it is no use answering.
    pub fn give_up(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Whether NetworkManager gave up on it, so it is no use answering.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Gives the secrets, one per field in the order of `fields`. Too many or too few is a
    /// refusal: nothing half-answered is sent. A value cannot be too long: a typed secret has
    /// no room for more than `MAX_VALUE`.
    pub fn answer(self, values: Vec<Typed>) {
        let right = values.len() == self.fields.len();
        let _ = self.reply.send(right.then_some(values));
    }

    /// The user does not want to give them.
    pub fn refuse(self) {
        let _ = self.reply.send(None);
    }
}

/// Starts answering for NetworkManager on `connection`: the agent is served, and
/// NetworkManager is told about it. Each request comes out of `questions`.
pub async fn serve(
    connection: &Connection,
    questions: mpsc::Sender<Question>,
) -> Result<(), String> {
    connection
        .object_server()
        .at(PATH, agent::Agent::new(questions))
        .await
        .map_err(|e| e.to_string())?;
    register(connection).await
}

/// Tells NetworkManager about the agent, asking for the hints of VPN plugins and, for a
/// NetworkManager that does not know them, without.
async fn register(connection: &Connection) -> Result<(), String> {
    let manager = Proxy::new(connection, SERVICE, MANAGER_PATH, MANAGER)
        .await
        .map_err(|e| e.to_string())?;
    let with = manager
        .call::<_, _, ()>(
            "RegisterWithCapabilities",
            &(IDENTIFIER, CAPABILITY_VPN_HINTS),
        )
        .await;
    let unknown = match &with {
        Err(zbus::Error::MethodError(name, ..)) => name.ends_with(".UnknownMethod"),
        Err(zbus::Error::FDO(error)) => matches!(**error, zbus::fdo::Error::UnknownMethod(_)),
        _ => false,
    };
    if unknown {
        return manager
            .call::<_, _, ()>("Register", &(IDENTIFIER,))
            .await
            .map_err(|e| e.to_string());
    }
    with.map_err(|e| e.to_string())
}

#[cfg(test)]
mod login_tests;
#[cfg(test)]
mod request_tests;
#[cfg(test)]
mod tests;

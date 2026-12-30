//! The D-Bus object polkit calls when someone must authenticate, and what it asks of
//! the screen. The screen is not here: the agent sends [`Ask`] values on a channel
//! and waits for the answers.

use std::{collections::HashMap, path::PathBuf, sync::Mutex};

use sysdeck_core::typed::Typed;
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
};
use zbus::{Connection, interface, message::Header};

use crate::{
    caller,
    connect::SystemHelper,
    identity::{self, Identity},
    line::Event,
};

/// Where the agent object is served on the bus.
pub const AGENT_PATH: &str = "/org/sysdeck/PolkitAgent";

/// How many wrong passwords end the request.
pub const MAX_ATTEMPTS: usize = 3;

/// What polkit is asking, for the screen to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Challenge {
    pub action_id: String,
    /// Polkit's own text, already translated.
    pub message: String,
    /// The user whose password is wanted.
    pub user: String,
}

/// What the agent needs from the screen.
#[derive(Debug)]
pub enum Ask {
    /// A request starts.
    Begin(Challenge),
    /// PAM wants text. `None` as the reply means the user gave up.
    Prompt {
        text: String,
        echo: bool,
        reply: oneshot::Sender<Option<Typed>>,
    },
    /// A message from PAM, for the user to read.
    Notice { text: String, error: bool },
    /// The password was wrong; this many attempts remain.
    Failed { attempts_left: usize },
    /// The request is over, however it ended.
    End,
}

/// What polkit hears back; `Cancelled` is the name it expects for a dismissed prompt.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
pub enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Failed(String),
    Cancelled(String),
}

pub struct Agent {
    helper: SystemHelper,
    asks: mpsc::Sender<Ask>,
    /// The Tokio runtime the work runs on: zbus calls the methods from its own executor.
    runtime: Handle,
    passwd: PathBuf,
    own_uid: u32,
    /// Requests being served, by cookie, each with the way to cancel it.
    pending: Mutex<HashMap<String, oneshot::Sender<()>>>,
    /// Held by the request that the screen serves.
    serving: tokio::sync::Mutex<()>,
}

impl Agent {
    /// The agent and the channel the screen reads its asks from. Do the work on the
    /// runtime `runtime` refers to.
    pub fn new(helper: SystemHelper, runtime: Handle) -> (Self, mpsc::Receiver<Ask>) {
        let (asks, receiver) = mpsc::channel(16);
        let agent = Self {
            helper,
            asks,
            runtime,
            passwd: PathBuf::from("/etc/passwd"),
            own_uid: identity::own_uid(),
            pending: Mutex::new(HashMap::new()),
            serving: tokio::sync::Mutex::new(()),
        };
        (agent, receiver)
    }

    /// Reads user names from `passwd` instead of `/etc/passwd`.
    pub fn with_passwd(mut self, passwd: impl Into<PathBuf>) -> Self {
        self.passwd = passwd.into();
        self
    }
}

#[interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    // The arguments are the method of polkit's interface, plus the header and the connection.
    #[allow(clippy::too_many_arguments)]
    async fn begin_authentication(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        action_id: String,
        message: String,
        _icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<Identity>,
    ) -> Result<(), AgentError> {
        caller::require_polkit(connection, header.sender())
            .await
            .map_err(|caller::Refused(reason)| AgentError::Failed(reason))?;
        let users = identity::load_users(&self.passwd);
        let user = identity::choose(&identities, self.own_uid, &users)
            .ok_or_else(|| AgentError::Failed("no user to authenticate as".into()))?;
        let challenge = Challenge {
            action_id,
            message,
            user: user.clone(),
        };
        let (cancel, mut cancelled) = oneshot::channel();
        self.pending.lock().unwrap().insert(cookie.clone(), cancel);
        // One request at a time: the screen shows one, and its answer goes to one helper. Two at
        // once showed the text of one and gave the password to the other, and the end of one
        // took the window of the other (finding A-43 of the audit of 2026-12-29). A request that
        // polkit gives up on while it waits for its turn ends with nothing shown.
        let _turn = tokio::select! {
            turn = self.serving.lock() => turn,
            _ = &mut cancelled => {
                self.pending.lock().unwrap().remove(&cookie);
                return Err(AgentError::Cancelled("cancelled by polkit".into()));
            }
        };
        if let Err(error) = send(&self.asks, Ask::Begin(challenge)).await {
            self.pending.lock().unwrap().remove(&cookie);
            return Err(error);
        }
        let (helper, asks, cookie_for_work) =
            (self.helper.clone(), self.asks.clone(), cookie.clone());
        let mut work = self
            .runtime
            .spawn(async move { converse(&helper, &asks, &user, &cookie_for_work).await });
        let result = tokio::select! {
            done = &mut work => done.unwrap_or_else(|e| Err(AgentError::Failed(e.to_string()))),
            _ = cancelled => {
                work.abort();
                Err(AgentError::Cancelled("cancelled by polkit".into()))
            }
        };
        self.pending.lock().unwrap().remove(&cookie);
        let _ = self.asks.send(Ask::End).await;
        result
    }

    async fn cancel_authentication(&self, cookie: String) {
        let cancel = self.pending.lock().unwrap().remove(&cookie);
        if let Some(cancel) = cancel {
            let _ = cancel.send(());
        }
    }
}

/// Talks to the helper until the user is authenticated, gives up, or runs out of
/// attempts. A new helper session per attempt, as polkit's own agents do.
async fn converse(
    helper: &SystemHelper,
    asks: &mpsc::Sender<Ask>,
    user: &str,
    cookie: &str,
) -> Result<(), AgentError> {
    for attempt in 1..=MAX_ATTEMPTS {
        let mut session = helper.open(user, cookie).await.map_err(failed)?;
        loop {
            match session.next_event().await.map_err(failed)? {
                Event::Prompt { text, echo } => {
                    let answer = prompt(asks, text, echo).await?;
                    session.answer(answer.expose()).await.map_err(failed)?;
                }
                Event::Info(text) => notice(asks, text, false).await?,
                Event::Error(text) => notice(asks, text, true).await?,
                Event::Done(true) => return Ok(()),
                Event::Done(false) => break,
            }
        }
        let attempts_left = MAX_ATTEMPTS - attempt;
        send(asks, Ask::Failed { attempts_left }).await?;
    }
    Err(AgentError::Failed("authentication failed".into()))
}

/// Asks the screen for text; the user dismissing it cancels the whole request.
async fn prompt(asks: &mpsc::Sender<Ask>, text: String, echo: bool) -> Result<Typed, AgentError> {
    let (reply, answer) = oneshot::channel();
    send(asks, Ask::Prompt { text, echo, reply }).await?;
    match answer.await {
        Ok(Some(text)) => Ok(text),
        _ => Err(dismissed()),
    }
}

async fn notice(asks: &mpsc::Sender<Ask>, text: String, error: bool) -> Result<(), AgentError> {
    send(asks, Ask::Notice { text, error }).await
}

/// A screen that is gone cannot be asked, which is as good as the user giving up.
async fn send(asks: &mpsc::Sender<Ask>, ask: Ask) -> Result<(), AgentError> {
    asks.send(ask).await.map_err(|_| dismissed())
}

fn dismissed() -> AgentError {
    AgentError::Cancelled("the prompt was dismissed".into())
}

fn failed(error: std::io::Error) -> AgentError {
    AgentError::Failed(error.to_string())
}

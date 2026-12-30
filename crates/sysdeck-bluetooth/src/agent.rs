//! The agent BlueZ calls while a pairing that this panel started goes on.
//!
//! Pairing needs the user: to compare a number on both screens, to type a PIN, or to
//! type on the device a code that is shown here. BlueZ asks the program that started the
//! pairing, through the agent that program has registered, so only pairings started
//! from here come to this agent. The ones a device starts on its own go to the default
//! agent of the desktop, and nothing pops up in sysdeck for them.
//!
//! Each question is sent to the panel, which shows it and answers. Waiting for the answer
//! is bounded: with nobody there the pairing is refused.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::future::{Either, select};
use sysdeck_core::dbus::owner::require_owner;
use sysdeck_panel::Outbox;
use tokio::{runtime::Handle, sync::oneshot};
use zbus::{Connection, ObjectPath, message::Header};

use crate::{job::Message, model::clean_name};

/// Where this agent is served on our own connection.
pub const PATH: &str = "/org/sysdeck/bluetooth/agent";
/// The only caller whose questions are put to the user.
const BLUEZ: &str = "org.bluez";
/// What this agent can do: show a code, ask yes or no, and take typed input.
pub const CAPABILITY: &str = "KeyboardDisplay";
/// How long a question waits for its answer.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(30);
/// The largest passkey Bluetooth has: six digits.
pub const MAX_PASSKEY: u32 = 999_999;
/// The longest legacy PIN.
pub const MAX_PIN: usize = 16;

/// What BlueZ wants from the user, or to tell them.
#[derive(Debug)]
pub enum Ask {
    /// Do both screens show this number?
    Confirm { device: String, passkey: u32 },
    /// May this device pair?
    Authorize { device: String },
    /// The PIN of the device.
    Pin { device: String },
    /// The code the device shows.
    Passkey { device: String },
    /// A PIN to type on the device.
    ShowPin { device: String, pin: String },
    /// A code to type on the device, and how many digits of it have been typed.
    ShowPasskey {
        device: String,
        passkey: u32,
        entered: u16,
    },
    /// BlueZ ended the pairing, or the time ran out: what is shown for it goes.
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Pin(String),
    Passkey(u32),
}

/// A question for the user, and where the answer goes when it needs one.
#[derive(Debug)]
pub struct Request {
    pub ask: Ask,
    pub reply: Option<oneshot::Sender<Answer>>,
}

/// The errors BlueZ understands from an agent.
#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.bluez.Error")]
pub enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

fn rejected() -> Refusal {
    Refusal::Rejected("refused".into())
}

fn canceled() -> Refusal {
    Refusal::Canceled("canceled".into())
}

/// The device that a pairing started here is going on with, if one is: only questions about it
/// are put to the user.
pub type Pairing = Arc<Mutex<Option<String>>>;

pub struct Agent {
    out: Outbox,
    wait: Duration,
    /// The runtime that keeps time. BlueZ's calls are answered on the executor of the bus
    /// connection, which is not Tokio's and has no clock, so the timer is started here.
    runtime: Handle,
    pairing: Pairing,
}

impl Agent {
    /// An agent whose questions wait [`ANSWER_WITHIN`]. Made from inside the Tokio runtime.
    pub fn new(out: Outbox, pairing: Pairing) -> Self {
        Self::waiting(out, ANSWER_WITHIN, pairing)
    }

    pub fn waiting(out: Outbox, wait: Duration, pairing: Pairing) -> Self {
        Self {
            out,
            wait,
            runtime: Handle::current(),
            pairing,
        }
    }

    /// Whether the question may be put: it comes from BlueZ, and is about the device of the
    /// pairing going on. The object is on the system bus for as long as the panel lives, and
    /// what the user types in answer goes back to whoever asked (finding A-60 of the audit of
    /// 2026-12-29).
    async fn admitted(
        &self,
        header: &Header<'_>,
        connection: &Connection,
        device: Option<&ObjectPath<'_>>,
    ) -> Result<(), Refusal> {
        require_owner(connection, header.sender(), BLUEZ)
            .await
            .map_err(|_| rejected())?;
        let pairing = self
            .pairing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        match (pairing, device) {
            (Some(pairing), Some(device)) if pairing == device.as_str() => Ok(()),
            (Some(_), None) => Ok(()),
            _ => Err(rejected()),
        }
    }

    async fn show(&self, ask: Ask) -> bool {
        self.out
            .send(Message::Ask(Request { ask, reply: None }))
            .await
    }

    /// Puts a question to the user and waits for the answer.
    async fn ask(&self, ask: Ask) -> Result<Answer, Refusal> {
        let (reply, answer) = oneshot::channel();
        let request = Request {
            ask,
            reply: Some(reply),
        };
        if !self.out.send(Message::Ask(request)).await {
            return Err(canceled());
        }
        // The sleep is made inside the task: making it registers it with the clock.
        let wait = self.wait;
        let timer = self
            .runtime
            .spawn(async move { tokio::time::sleep(wait).await });
        match select(answer, timer).await {
            Either::Left((Ok(answer), timer)) => {
                timer.abort();
                Ok(answer)
            }
            // The panel let the question go: the user gave up.
            Either::Left((Err(_), timer)) => {
                timer.abort();
                Err(canceled())
            }
            Either::Right(_) => {
                self.show(Ask::Cancel).await;
                Err(rejected())
            }
        }
    }

    async fn yes_or_no(&self, ask: Ask) -> Result<(), Refusal> {
        match self.ask(ask).await? {
            Answer::Yes => Ok(()),
            _ => Err(rejected()),
        }
    }
}

fn name(device: &ObjectPath<'_>) -> String {
    device.to_string()
}

/// What is asked once a question is admitted.
impl Agent {
    async fn pin_code(&self, device: ObjectPath<'_>) -> Result<String, Refusal> {
        match self
            .ask(Ask::Pin {
                device: name(&device),
            })
            .await?
        {
            Answer::Pin(pin) if (1..=MAX_PIN).contains(&pin.len()) => Ok(pin),
            _ => Err(rejected()),
        }
    }

    async fn show_pin(&self, device: ObjectPath<'_>, pincode: String) {
        let ask = Ask::ShowPin {
            device: name(&device),
            pin: clean_name(&pincode),
        };
        self.show(ask).await;
    }

    async fn passkey(&self, device: ObjectPath<'_>) -> Result<u32, Refusal> {
        match self
            .ask(Ask::Passkey {
                device: name(&device),
            })
            .await?
        {
            Answer::Passkey(passkey) if passkey <= MAX_PASSKEY => Ok(passkey),
            _ => Err(rejected()),
        }
    }

    async fn show_passkey(&self, device: ObjectPath<'_>, passkey: u32, entered: u16) {
        let ask = Ask::ShowPasskey {
            device: name(&device),
            passkey,
            entered,
        };
        self.show(ask).await;
    }

    async fn confirmation(&self, device: ObjectPath<'_>, passkey: u32) -> Result<(), Refusal> {
        let ask = Ask::Confirm {
            device: name(&device),
            passkey,
        };
        self.yes_or_no(ask).await
    }

    async fn authorization(&self, device: ObjectPath<'_>) -> Result<(), Refusal> {
        self.yes_or_no(Ask::Authorize {
            device: name(&device),
        })
        .await
    }

    /// BlueZ ended the pairing: what is shown for it goes.
    async fn take_down(&self) {
        self.show(Ask::Cancel).await;
    }
}

mod bus;
#[cfg(test)]
mod tests;

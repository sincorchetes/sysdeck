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

use std::time::Duration;

use futures_util::future::{Either, select};
use sysdeck_panel::Outbox;
use tokio::{runtime::Handle, sync::oneshot};
use zbus::{ObjectPath, interface};

use crate::{job::Message, model::clean_name};

/// Where this agent is served on our own connection.
pub const PATH: &str = "/org/sysdeck/bluetooth/agent";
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

pub struct Agent {
    out: Outbox,
    wait: Duration,
    /// The runtime that keeps time. BlueZ's calls are answered on the executor of the bus
    /// connection, which is not Tokio's and has no clock, so the timer is started here.
    runtime: Handle,
}

impl Agent {
    /// An agent whose questions wait [`ANSWER_WITHIN`]. Made from inside the Tokio runtime.
    pub fn new(out: Outbox) -> Self {
        Self::waiting(out, ANSWER_WITHIN)
    }

    pub fn waiting(out: Outbox, wait: Duration) -> Self {
        Self {
            out,
            wait,
            runtime: Handle::current(),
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

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    async fn request_pin_code(&self, device: ObjectPath<'_>) -> Result<String, Refusal> {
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

    async fn display_pin_code(&self, device: ObjectPath<'_>, pincode: String) {
        let ask = Ask::ShowPin {
            device: name(&device),
            pin: clean_name(&pincode),
        };
        self.show(ask).await;
    }

    async fn request_passkey(&self, device: ObjectPath<'_>) -> Result<u32, Refusal> {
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

    async fn display_passkey(&self, device: ObjectPath<'_>, passkey: u32, entered: u16) {
        let ask = Ask::ShowPasskey {
            device: name(&device),
            passkey,
            entered,
        };
        self.show(ask).await;
    }

    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
    ) -> Result<(), Refusal> {
        let ask = Ask::Confirm {
            device: name(&device),
            passkey,
        };
        self.yes_or_no(ask).await
    }

    async fn request_authorization(&self, device: ObjectPath<'_>) -> Result<(), Refusal> {
        self.yes_or_no(Ask::Authorize {
            device: name(&device),
        })
        .await
    }

    /// Letting a device use a service is not part of pairing, and nothing here asks for
    /// it: it is refused.
    fn authorize_service(&self, _device: ObjectPath<'_>, _uuid: String) -> Result<(), Refusal> {
        Err(rejected())
    }

    async fn cancel(&self) {
        self.show(Ask::Cancel).await;
    }
}

#[cfg(test)]
mod tests;

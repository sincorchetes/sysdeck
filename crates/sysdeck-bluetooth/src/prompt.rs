//! The question the user is answering while a pairing goes on: what is asked, what has
//! been typed so far, and what each key does about it.

use crossterm::event::KeyCode;
use tokio::sync::oneshot;

use crate::agent::{Answer, Ask, MAX_PIN, Request};

/// Digits of a passkey.
pub const PASSKEY_DIGITS: usize = 6;

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    /// Do both screens show this number?
    Confirm(u32),
    /// May the device pair?
    Authorize,
    /// The PIN of the device, as typed so far.
    Pin(String),
    /// The code the device shows, as typed so far.
    Passkey(String),
    /// A PIN to type on the device.
    ShowPin(String),
    /// A code to type on the device, and how many digits of it were typed.
    ShowPasskey { passkey: u32, entered: u16 },
}

/// What a key did to the question.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still on screen.
    Open,
    /// It was answered, and is gone.
    Answered,
    /// The user wants out of a pairing that only shows a code: nothing to answer, so
    /// the pairing itself is to be canceled.
    CancelPairing,
}

#[derive(Debug)]
pub struct Prompt {
    /// The name of the device, for the title.
    pub device: String,
    pub kind: Kind,
    reply: Option<oneshot::Sender<Answer>>,
}

impl Prompt {
    /// The question for a request, or `None` for the one that only takes one away.
    /// `name` turns the device path BlueZ gave into what the user knows it as.
    pub fn from_request(request: Request, name: impl Fn(&str) -> String) -> Option<Self> {
        let (device, kind) = match request.ask {
            Ask::Confirm { device, passkey } => (device, Kind::Confirm(passkey)),
            Ask::Authorize { device } => (device, Kind::Authorize),
            Ask::Pin { device } => (device, Kind::Pin(String::new())),
            Ask::Passkey { device } => (device, Kind::Passkey(String::new())),
            Ask::ShowPin { device, pin } => (device, Kind::ShowPin(pin)),
            Ask::ShowPasskey {
                device,
                passkey,
                entered,
            } => (device, Kind::ShowPasskey { passkey, entered }),
            Ask::Cancel => return None,
        };
        Some(Self {
            device: name(&device),
            kind,
            reply: request.reply,
        })
    }

    /// Whether BlueZ is waiting for this one to be answered.
    pub fn is_waited_on(&self) -> bool {
        self.reply.is_some()
    }

    /// Answers it, if anyone is waiting.
    pub fn answer(&mut self, answer: Answer) {
        if let Some(reply) = self.reply.take() {
            // The agent may have given up already; then nobody needs the answer.
            let _ = reply.send(answer);
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        match &mut self.kind {
            Kind::Confirm(_) | Kind::Authorize => self.yes_or_no(code),
            Kind::Pin(text) => match code {
                KeyCode::Char(c) if (c.is_ascii_graphic() || c == ' ') && text.len() < MAX_PIN => {
                    text.push(c);
                    Outcome::Open
                }
                KeyCode::Backspace => {
                    text.pop();
                    Outcome::Open
                }
                KeyCode::Enter if !text.is_empty() => {
                    let pin = std::mem::take(text);
                    self.settle(Answer::Pin(pin))
                }
                KeyCode::Esc => self.settle(Answer::No),
                _ => Outcome::Open,
            },
            Kind::Passkey(text) => match code {
                KeyCode::Char(c) if c.is_ascii_digit() && text.len() < PASSKEY_DIGITS => {
                    text.push(c);
                    Outcome::Open
                }
                KeyCode::Backspace => {
                    text.pop();
                    Outcome::Open
                }
                KeyCode::Enter if !text.is_empty() => {
                    let passkey = text.parse().unwrap_or(0);
                    self.settle(Answer::Passkey(passkey))
                }
                KeyCode::Esc => self.settle(Answer::No),
                _ => Outcome::Open,
            },
            Kind::ShowPin(_) | Kind::ShowPasskey { .. } => match code {
                KeyCode::Esc => Outcome::CancelPairing,
                _ => Outcome::Open,
            },
        }
    }

    fn yes_or_no(&mut self, code: KeyCode) -> Outcome {
        match code {
            KeyCode::Char('y') | KeyCode::Enter => self.settle(Answer::Yes),
            KeyCode::Char('n') | KeyCode::Esc => self.settle(Answer::No),
            _ => Outcome::Open,
        }
    }

    fn settle(&mut self, answer: Answer) -> Outcome {
        self.answer(answer);
        Outcome::Answered
    }
}

#[cfg(test)]
mod tests;

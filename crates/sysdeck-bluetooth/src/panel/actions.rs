//! What the keys of the panel ask BlueZ to do, and how the panel takes what comes back.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::BluetoothPanel;
use crate::{
    agent::{Answer, Request},
    bluez::Command,
    model::device_name,
    prompt::{Outcome, Prompt},
};

impl BluetoothPanel {
    /// Queues a command for the job. `false` when the queue is full, and says so.
    pub(super) fn send(&mut self, command: Command) -> bool {
        match self.commands.try_send(command) {
            Ok(()) => {
                self.pending += 1;
                true
            }
            Err(_) => {
                self.notice = Some(t!("busy").into_owned());
                false
            }
        }
    }

    pub(super) fn toggle_power(&mut self) {
        if let Some(adapter) = self.adapter() {
            let command = Command::Power {
                adapter: adapter.path.clone(),
                on: !adapter.powered,
            };
            self.send(command);
        }
    }

    pub(super) fn toggle_scan(&mut self) {
        let Some(adapter) = self.adapter() else {
            return;
        };
        if !adapter.powered {
            self.notice = Some(t!("turn_on_first").into_owned());
            return;
        }
        let command = Command::Scan {
            adapter: adapter.path.clone(),
            on: !adapter.discovering,
        };
        self.send(command);
    }

    pub(super) fn toggle_connection(&mut self) {
        let Some(device) = self.current() else {
            return;
        };
        let path = device.path.clone();
        let command = if device.connected {
            Command::Disconnect { device: path }
        } else {
            Command::Connect { device: path }
        };
        self.send(command);
    }

    pub(super) fn toggle_trust(&mut self) {
        if let Some(device) = self.current() {
            let command = Command::Trust {
                device: device.path.clone(),
                on: !device.trusted,
            };
            self.send(command);
        }
    }

    /// Stops sharing the connection at once; to start it, asks first, because it gives the
    /// machine's connection to the devices that connect.
    pub(super) fn toggle_sharing(&mut self) {
        let Some(adapter) = self.adapter() else {
            return;
        };
        if adapter.sharing {
            self.share(false);
        } else if adapter.powered {
            self.sharing_question = true;
        } else {
            self.notice = Some(t!("turn_on_first").into_owned());
        }
    }

    pub(super) fn share(&mut self, on: bool) {
        if let Some(adapter) = self.adapter() {
            let command = Command::Share {
                adapter: adapter.path.clone(),
                on,
            };
            self.send(command);
        }
    }

    /// Uses the network of the device under the cursor, or leaves it. Only a paired device
    /// that offers it can be used.
    pub(super) fn toggle_network(&mut self) {
        let Some(device) = self.current() else {
            return;
        };
        let Some(in_use) = device.network else {
            self.notice = Some(t!("no_network").into_owned());
            return;
        };
        let command = Command::UseNetwork {
            device: device.path.clone(),
            address: device.address.clone(),
            name: device.alias.clone(),
            on: !in_use,
        };
        self.send(command);
    }

    pub(super) fn ask_to_forget(&mut self) {
        self.forgetting = self.current().map(|d| d.path.clone());
    }

    pub(super) fn forget(&mut self, device: String) {
        if let Some(adapter) = self.adapter() {
            let command = Command::Forget {
                adapter: adapter.path.clone(),
                device,
            };
            self.send(command);
        }
    }

    /// The name of the device waiting to be forgotten, for the question.
    pub(crate) fn forgetting_name(&self) -> Option<&str> {
        let path = self.forgetting.as_ref()?;
        self.devices()
            .iter()
            .find(|d| &d.path == path)
            .map(|d| d.alias.as_str())
    }

    /// Pairs with the device under the cursor, one pairing at a time.
    pub(super) fn start_pairing(&mut self) {
        let Some(device) = self.current() else {
            return;
        };
        if device.paired {
            self.notice = Some(t!("already_paired", name = device.alias).into_owned());
            return;
        }
        if self.pairing.is_some() {
            self.notice = Some(t!("pairing_busy").into_owned());
            return;
        }
        let path = device.path.clone();
        if self.send(Command::Pair {
            device: path.clone(),
        }) {
            self.pairing = Some(path);
        }
    }

    /// Gives up the pairing that is going on.
    fn cancel_pairing(&mut self) {
        if let Some(device) = self.pairing.clone() {
            self.send(Command::CancelPairing { device });
        }
    }

    /// A key while BlueZ is asking something.
    pub(super) fn answer_prompt(&mut self, code: KeyCode) {
        let Some(prompt) = &mut self.prompt else {
            return;
        };
        match prompt.handle_key(code) {
            Outcome::Open => {}
            Outcome::Answered => self.prompt = None,
            Outcome::CancelPairing => {
                self.prompt = None;
                self.cancel_pairing();
            }
        }
    }

    /// What BlueZ asks while it pairs: it replaces a code that was only being shown, takes
    /// away what was asked when BlueZ withdraws it, and is refused when the user is
    /// already answering another question.
    pub(super) fn receive(&mut self, request: Request) {
        let devices = self.devices().to_vec();
        let Some(mut asked) = Prompt::from_request(request, |path| device_name(path, &devices))
        else {
            self.prompt = None;
            return;
        };
        match &self.prompt {
            Some(current) if current.is_waited_on() && asked.is_waited_on() => {
                asked.answer(Answer::No);
            }
            _ => self.prompt = Some(asked),
        }
    }

    /// A command is done. A pairing that ends takes its question with it, and a command that
    /// did not work says why.
    pub(super) fn finish(&mut self, command: &Command, result: Result<(), String>) {
        self.pending = self.pending.saturating_sub(1);
        if matches!(command, Command::Pair { .. }) {
            self.pairing = None;
            self.prompt = None;
        }
        if let Err(reason) = result {
            self.notice = Some(reason);
        }
    }
}

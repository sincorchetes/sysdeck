//! Sending files from the panel to another device: over Bluetooth, and next by email.
//!
//! A file leaves through D-Bus, like everything else that is not the disk: BlueZ's OBEX
//! service (`org.bluez.obex`, on the session bus) takes it to a paired device, which asks its
//! user whether to accept it. What this module sends is a path, not the file: the OBEX service
//! reads it itself, as the user.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

mod bluetooth;
mod bus;
mod obex;

pub use bus::Bus;

/// Most files sent at once, and most devices offered.
pub const MAX_FILES: usize = 20;
pub const MAX_PEERS: usize = 32;

/// A device the files can be sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    /// Six pairs of hexadecimal digits, the one thing that is checked before it is used.
    pub address: String,
    /// Chosen by the device itself: cleaned and bounded.
    pub name: String,
}

/// Where a transfer is: which file, and how much of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub file: String,
    /// The place of the file in the list, from 1.
    pub number: usize,
    pub total: usize,
    pub sent: u64,
    pub size: u64,
}

/// Why something could not be sent, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// BlueZ is not running.
    NoBluetooth,
    /// BlueZ's OBEX service is not running (a user service called `obex`).
    NoObex,
    /// The user stopped it.
    Cancelled,
    /// The device did not take it, or never answered.
    Refused,
    Other(String),
}

/// A request to stop a transfer, which the panel keeps and the transfer looks at.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl PartialEq for Cancel {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Cancel {}

/// What takes files to a device: the real one talks to BlueZ, tests use a fake.
pub trait Courier: Send + Sync + 'static {
    /// The paired devices that take files.
    fn devices(&self) -> BoxFuture<'_, Result<Vec<Peer>, Trouble>>;

    /// Sends `files`, one after another, saying where it is through `steps`. How many were
    /// sent is the answer.
    fn send(
        &self,
        peer: Peer,
        files: Vec<PathBuf>,
        steps: mpsc::Sender<Step>,
        cancel: Cancel,
    ) -> BoxFuture<'_, Result<usize, Trouble>>;
}

/// Whether `text` is six pairs of hexadecimal digits separated by colons.
pub fn valid_address(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests;

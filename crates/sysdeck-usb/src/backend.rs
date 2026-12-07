//! Backend contract between the USB & Thunderbolt panel and `/sys/bus/usb/devices`,
//! `org.usbguard1`, and `org.freedesktop.bolt`.

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

use crate::{
    model::{GuardTarget, Snapshot},
    safety::{BoltPin, UsbGuardPin},
};

mod bolt;
mod bus;

pub use bus::Bus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Deliberate key press asking polkit to unlock `org.usbguard1` device listing.
    UnlockGuard,
    UsbPolicy {
        pin: UsbGuardPin,
        target: GuardTarget,
        permanent: bool,
    },
    BoltAuthorize {
        pin: BoltPin,
    },
    BoltEnroll {
        pin: BoltPin,
    },
    BoltForget {
        pin: BoltPin,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    Other(String),
}

pub trait Peripherals: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
}

#[cfg(test)]
mod tests;

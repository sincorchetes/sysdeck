//! Finding printers that are connected but not set up: USB ones from sysfs and udev, network
//! ones from avahi (`docs/design/printing.md`, step 5). It only looks: no device is opened,
//! nothing is added, and nothing found is trusted (see `model`, `txt`).

use std::{future::Future, pin::Pin};

use zbus::Connection;

mod added;
mod avahi;
#[cfg(test)]
mod fake_avahi;
mod job;
mod model;
#[cfg(test)]
pub(crate) mod samples;
mod txt;
mod usb;

pub use added::Entry;
pub use job::{ask, poll};
pub use model::{Found, NetworkPrinter, ServiceKind, UsbPrinter};

use avahi::Patience;
use usb::Roots;

/// What the panel asks to look for printers; a test puts a fake in its place.
pub trait Discovery: Send + Sync + 'static {
    /// The printers on the USB buses. Reads files: it may block.
    fn usb(&self) -> Vec<UsbPrinter>;
    /// The printers announced on the network, or `None` if avahi is not there.
    fn network(&self) -> Pin<Box<dyn Future<Output = Option<Vec<NetworkPrinter>>> + Send + '_>>;
}

/// The real one: `/sys`, `/run/udev` and avahi on the system bus.
pub struct Local {
    roots: Roots,
    /// The system bus, opened on first use unless one was given.
    bus: Option<Connection>,
    patience: Patience,
}

impl Local {
    pub fn system() -> Self {
        Self {
            roots: Roots::system(),
            bus: None,
            patience: Patience::USUAL,
        }
    }

    #[cfg(test)]
    pub(crate) fn at(roots: Roots, bus: Option<Connection>, patience: Patience) -> Self {
        Self {
            roots,
            bus,
            patience,
        }
    }
}

impl Discovery for Local {
    fn usb(&self) -> Vec<UsbPrinter> {
        usb::scan(&self.roots)
    }

    fn network(&self) -> Pin<Box<dyn Future<Output = Option<Vec<NetworkPrinter>>> + Send + '_>> {
        Box::pin(async move {
            let bus = match &self.bus {
                Some(bus) => bus.clone(),
                None => Connection::system().await.ok()?,
            };
            avahi::search(&bus, self.patience).await
        })
    }
}

#[cfg(test)]
mod tests;

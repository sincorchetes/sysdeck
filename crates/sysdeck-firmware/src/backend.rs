//! Backend contract between the Firmware panel and `org.freedesktop.fwupd`.

use std::fs::File;

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

use crate::{fetch, model::Snapshot, safety::DevicePin};

mod bus;
mod error;
pub mod parse;

pub use bus::Bus;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    RefreshMetadata,
    Upgrade {
        pin: DevicePin,
        download_uri: String,
    },
    InstallLocal {
        pin: DevicePin,
        cab_path: String,
    },
    Activate {
        pin: DevicePin,
    },
    Unlock {
        pin: DevicePin,
    },
    Verify {
        device_id: String,
    },
    ClearResults {
        device_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    NoService,
    Other(String),
}

pub trait Firmware: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
}

/// Acquires open file descriptors for LVFS metadata and `.cab` firmware archives (network HTTPS or
/// local disk), abstracted so D-Bus tests run deterministically offline with sealed `memfd`s.
pub trait PayloadSource: Send + Sync + 'static {
    fn metadata_pair(&self, meta_url: &str, sig_url: &str) -> Result<(File, File), String>;
    fn remote_cab(&self, cab_url: &str) -> Result<File, String>;
    fn local_cab(&self, path: &str) -> Result<File, String>;
}

pub struct LivePayloads;

impl PayloadSource for LivePayloads {
    fn metadata_pair(&self, meta_url: &str, sig_url: &str) -> Result<(File, File), String> {
        fetch::fetch_metadata_pair(meta_url, sig_url)
    }

    fn remote_cab(&self, cab_url: &str) -> Result<File, String> {
        fetch::fetch_remote_cab(cab_url)
    }

    fn local_cab(&self, path: &str) -> Result<File, String> {
        fetch::open_local_cab(path)
    }
}

#[cfg(test)]
mod tests;

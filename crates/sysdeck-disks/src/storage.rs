//! Storage contract between the Disks panel and UDisks2 (`org.freedesktop.UDisks2`).
//! The panel depends only on [`Storage`], so tests drive a fake or a private D-Bus service.

use std::fmt;

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

use crate::model::{FsKind, Snapshot, TableKind};

mod bus;
mod helpers;
pub mod parse;

pub use bus::Bus;

/// A storage operation confirmed by a deliberate user key press.
#[derive(Clone, PartialEq, Eq)]
pub enum Action {
    Mount {
        block: String,
    },
    Unmount {
        block: String,
    },
    SwapStart {
        block: String,
    },
    SwapStop {
        block: String,
    },
    Unlock {
        block: String,
        passphrase: String,
    },
    Lock {
        block: String,
    },
    PowerOff {
        drive: String,
    },
    SmartRefresh {
        drive: String,
    },
    CreateTable {
        disk: String,
        kind: TableKind,
    },
    Format {
        block: String,
        fs: FsKind,
        label: String,
        passphrase: Option<String>,
    },
    CreatePartition {
        disk: String,
        offset: u64,
        size: u64,
        fs: FsKind,
        label: String,
        passphrase: Option<String>,
    },
    DeletePartition {
        partition: String,
    },
    ResizePartition {
        partition: String,
        current_size: u64,
        new_size: u64,
        has_filesystem: bool,
    },
}

/// Never prints passphrases in logs, test failures or panic messages.
impl fmt::Debug for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mount { block } => f.debug_struct("Mount").field("block", block).finish(),
            Self::Unmount { block } => f.debug_struct("Unmount").field("block", block).finish(),
            Self::SwapStart { block } => f.debug_struct("SwapStart").field("block", block).finish(),
            Self::SwapStop { block } => f.debug_struct("SwapStop").field("block", block).finish(),
            Self::Unlock { block, .. } => f
                .debug_struct("Unlock")
                .field("block", block)
                .field("passphrase", &"***")
                .finish(),
            Self::Lock { block } => f.debug_struct("Lock").field("block", block).finish(),
            Self::PowerOff { drive } => f.debug_struct("PowerOff").field("drive", drive).finish(),
            Self::SmartRefresh { drive } => f
                .debug_struct("SmartRefresh")
                .field("drive", drive)
                .finish(),
            Self::CreateTable { disk, kind } => f
                .debug_struct("CreateTable")
                .field("disk", disk)
                .field("kind", kind)
                .finish(),
            Self::Format {
                block,
                fs,
                label,
                passphrase,
            } => f
                .debug_struct("Format")
                .field("block", block)
                .field("fs", fs)
                .field("label", label)
                .field("encrypted", &passphrase.is_some())
                .finish(),
            Self::CreatePartition {
                disk,
                offset,
                size,
                fs,
                label,
                passphrase,
            } => f
                .debug_struct("CreatePartition")
                .field("disk", disk)
                .field("offset", offset)
                .field("size", size)
                .field("fs", fs)
                .field("label", label)
                .field("encrypted", &passphrase.is_some())
                .finish(),
            Self::DeletePartition { partition } => f
                .debug_struct("DeletePartition")
                .field("partition", partition)
                .finish(),
            Self::ResizePartition {
                partition,
                current_size,
                new_size,
                has_filesystem,
            } => f
                .debug_struct("ResizePartition")
                .field("partition", partition)
                .field("current_size", current_size)
                .field("new_size", new_size)
                .field("has_filesystem", has_filesystem)
                .finish(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    NoService,
    Other(String),
}

pub trait Storage: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
}

#[cfg(test)]
mod tests;

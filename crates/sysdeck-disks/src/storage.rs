//! Storage contract between the Disks panel and UDisks2 (`org.freedesktop.UDisks2`).
//! The panel depends only on [`Storage`], so tests drive a fake or a private D-Bus service.

use std::fmt;

use futures_util::future::BoxFuture;
use sysdeck_core::typed::Typed;
use tokio::sync::mpsc;

use crate::model::{Block, FsKind, Snapshot, TableKind};

mod bus;
mod guard;
mod helpers;
pub mod parse;

pub use bus::Bus;

/// Expected identity of a block device captured when a destructive prompt is opened, re-checked
/// against a fresh `GetManagedObjects` snapshot right before calling UDisks2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGuard {
    pub device: String,
    pub uuid: String,
    pub size: u64,
}

impl TargetGuard {
    pub fn of(block: &Block) -> Self {
        Self {
            device: block.device.clone(),
            uuid: block.uuid.clone(),
            size: block.size,
        }
    }

    pub fn matches(&self, live: &Block) -> bool {
        self.device == live.device && self.uuid == live.uuid && self.size == live.size
    }
}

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
        passphrase: Typed,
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
        guard: TargetGuard,
    },
    Format {
        block: String,
        fs: FsKind,
        label: String,
        passphrase: Option<Typed>,
        guard: TargetGuard,
    },
    CreatePartition {
        disk: String,
        offset: u64,
        size: u64,
        fs: FsKind,
        label: String,
        passphrase: Option<Typed>,
    },
    DeletePartition {
        partition: String,
        guard: TargetGuard,
    },
    ResizePartition {
        partition: String,
        current_size: u64,
        new_size: u64,
        has_filesystem: bool,
        guard: TargetGuard,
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
            Self::CreateTable { disk, kind, guard } => f
                .debug_struct("CreateTable")
                .field("disk", disk)
                .field("kind", kind)
                .field("guard", guard)
                .finish(),
            Self::Format {
                block,
                fs,
                label,
                passphrase,
                guard,
            } => f
                .debug_struct("Format")
                .field("block", block)
                .field("fs", fs)
                .field("label", label)
                .field("encrypted", &passphrase.is_some())
                .field("guard", guard)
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
            Self::DeletePartition { partition, guard } => f
                .debug_struct("DeletePartition")
                .field("partition", partition)
                .field("guard", guard)
                .finish(),
            Self::ResizePartition {
                partition,
                current_size,
                new_size,
                has_filesystem,
                guard,
            } => f
                .debug_struct("ResizePartition")
                .field("partition", partition)
                .field("current_size", current_size)
                .field("new_size", new_size)
                .field("has_filesystem", has_filesystem)
                .field("guard", guard)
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
mod fakes;
#[cfg(test)]
mod tests;

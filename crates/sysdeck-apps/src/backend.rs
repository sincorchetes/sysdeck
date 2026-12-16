//! Backend contract for the Apps panel: `systemd --user` `StartTransientUnit` / `ListUnits` /
//! `StopUnit` / `ResetFailedUnit` on the session bus, XDG `.desktop` catalog discovery, and
//! `config.toml` favorites persistence.

use futures_util::future::BoxFuture;
use sysdeck_core::favorite_app::FavoriteApp;

use crate::model::Snapshot;

mod bus;

pub use bus::SessionApps;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    LaunchTransient {
        name: String,
        program: String,
        args: Vec<String>,
        /// The PCI address of the graphics card to draw on, if not the usual one.
        gpu: Option<String>,
    },
    /// Remembers the card for an application (see `sysdeck_core::app_gpu`), or forgets it.
    SetGpu {
        key: String,
        gpu: Option<String>,
    },
    StopUnit(String),
    ResetFailed(String),
    TogglePin {
        desktop_id: String,
        name: String,
    },
    SaveFavorite {
        replacing: Option<String>,
        app: FavoriteApp,
    },
    DeleteFavorite(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Launched(String),
    Pinned { name: String, on: bool },
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    NoSessionBus,
    Other(String),
}

pub trait Apps: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<Outcome, Trouble>>;
}

#[cfg(test)]
mod tests;

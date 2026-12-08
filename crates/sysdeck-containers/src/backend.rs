//! Backend contract between the Containers panel and Podman / Docker Unix sockets.

use futures_util::future::BoxFuture;

use crate::{model::Snapshot, safety::TargetPin};

mod client;
pub mod discover;
pub mod parse;

pub use client::SocketClient;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    SwitchEngine(usize),
    Start(String),
    Stop(String),
    Restart(String),
    Pause(String),
    Unpause(String),
    RemoveContainer(TargetPin),
    RemoveImage(TargetPin),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    NoSocket,
    Other(String),
}

pub trait Containers: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;
    fn logs(&self, id: String, name: String) -> BoxFuture<'_, Result<Vec<String>, Trouble>>;
}

#[cfg(test)]
mod tests;

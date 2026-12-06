//! What the panel asks of the sound server. The panel only knows this trait, so the real
//! server can be replaced by a fake in the tests.

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

use crate::model::{Snapshot, Target};

/// A change the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The raw volume of every channel.
    Volume {
        target: Target,
        raw: Vec<u32>,
    },
    Mute {
        target: Target,
        muted: bool,
    },
    /// Make the output (or input) called `id` the one that is used.
    Default {
        output: bool,
        id: String,
    },
    Profile {
        card: u32,
        profile: String,
    },
}

/// Why the server could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// There is no PipeWire PulseAudio server to talk to.
    NoServer,
    Other(String),
}

pub trait Sound: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;
    /// Follows the server: sends `()` for each change until the connection is lost (an error)
    /// or the receiver is dropped (`Ok`).
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
}

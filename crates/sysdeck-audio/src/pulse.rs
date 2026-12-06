//! The real sound server: PipeWire, through the PulseAudio protocol that `pipewire-pulse`
//! speaks on a socket in the runtime folder of the user. It is the one exception to "everything
//! goes through D-Bus and systemd" of this panel (see AGENTS.md): PipeWire has no D-Bus API for
//! volumes or devices. The protocol is spoken by the `pulseaudio` crate, in Rust, with no
//! `unsafe` of ours and no C library; no process is spawned.
//!
//! Each reading and each change opens its own short connection on a blocking task, so nothing
//! is kept between them and a server that stops answering holds a thread for a few seconds
//! at most.

use futures_util::future::BoxFuture;
use tokio::task::spawn_blocking;

use crate::{
    model::Snapshot,
    sound::{Action, Sound, Trouble},
};

mod act;
mod map;
mod read;
mod wire;

pub struct Pulse;

impl Sound for Pulse {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(blocking(read::snapshot))
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(blocking(move || act::perform(&action)))
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Trouble> + Send + 'static,
) -> Result<T, Trouble> {
    spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(Trouble::Other(e.to_string())))
}

#[cfg(test)]
mod tests;

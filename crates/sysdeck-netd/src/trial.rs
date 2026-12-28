//! One change on trial: written and applied, then kept only if it is confirmed in time. Over
//! SSH this is what stands between a mistake and a server nobody can reach.

use std::{sync::Arc, time::Duration};

use sysdeck_core::netplan::Change;
use tokio::{runtime::Handle, sync::Mutex};

use crate::{
    apply::Apply,
    files::Disk,
    yaml::{self, Refusal},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(Refusal),
    /// Another change waits to be confirmed.
    Busy,
    /// There is nothing to confirm, or it is another user's.
    NotYours,
    /// The files of netplan are not the service's to read or write: it was not given them.
    NotGranted,
    Disk(String),
    /// It was written, could not be applied, and was put back.
    NotApplied(String),
}

struct Waiting {
    uid: u32,
    interface: String,
    number: u64,
}

#[derive(Default)]
struct State {
    waiting: Option<Waiting>,
    number: u64,
}

struct Inner<A> {
    disk: Disk,
    applier: A,
    state: Mutex<State>,
    window: Duration,
}

pub struct Trial<A>(Arc<Inner<A>>);

impl<A> Clone for Trial<A> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

pub(crate) fn disk(error: std::io::Error) -> Failure {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => Failure::NotGranted,
        _ => Failure::Disk(error.to_string()),
    }
}

impl<A: Apply + Send + Sync + 'static> Trial<A> {
    pub fn new(files: Disk, applier: A, window: Duration) -> Self {
        Self(Arc::new(Inner {
            disk: files,
            applier,
            state: Mutex::default(),
            window,
        }))
    }

    pub fn files(&self) -> &Disk {
        &self.0.disk
    }

    /// Puts back whatever was left unconfirmed, as when the service was stopped.
    pub async fn recover(&self) -> Result<(), Failure> {
        let mut state = self.0.state.lock().await;
        if !self.0.disk.pending() {
            return Ok(());
        }
        let interface = state.waiting.take().map(|w| w.interface);
        self.put_back(&interface.unwrap_or_default()).await
    }

    async fn put_back(&self, interface: &str) -> Result<(), Failure> {
        self.0.disk.revert().map_err(disk)?;
        self.0
            .applier
            .apply(interface)
            .await
            .map_err(Failure::NotApplied)
    }

    /// Must run inside `runtime`, which also waits for the confirmation.
    pub async fn start(&self, change: &Change, uid: u32, runtime: &Handle) -> Result<(), Failure> {
        let mut state = self.0.state.lock().await;
        if state.waiting.is_some() || self.0.disk.pending() {
            return Err(Failure::Busy);
        }
        let files = self.0.disk.read().map_err(disk)?;
        let changed = yaml::apply(&files, change).map_err(Failure::Refused)?;
        self.0.disk.write(&files, &changed).map_err(disk)?;
        if let Err(reason) = self.0.applier.apply(change.name()).await {
            // Best effort: what matters is that the files are as they were.
            let _ = self.put_back(change.name()).await;
            return Err(Failure::NotApplied(reason));
        }
        state.number = state.number.saturating_add(1);
        let number = state.number;
        state.waiting = Some(Waiting {
            uid,
            interface: change.name().to_owned(),
            number,
        });
        let trial = self.clone();
        runtime.spawn(async move { trial.expire(number).await });
        Ok(())
    }

    async fn expire(&self, number: u64) {
        tokio::time::sleep(self.0.window).await;
        let mut state = self.0.state.lock().await;
        if state.waiting.as_ref().is_none_or(|w| w.number != number) {
            return;
        }
        let Some(waiting) = state.waiting.take() else {
            return;
        };
        if let Err(error) = self.put_back(&waiting.interface).await {
            eprintln!("sysdeck-netd: could not put the network back: {error:?}");
        }
    }

    fn take(state: &mut State, uid: u32) -> Result<Waiting, Failure> {
        match state.waiting.take() {
            Some(waiting) if waiting.uid == uid => Ok(waiting),
            other => {
                state.waiting = other;
                Err(Failure::NotYours)
            }
        }
    }

    pub async fn confirm(&self, uid: u32) -> Result<(), Failure> {
        let mut state = self.0.state.lock().await;
        Self::take(&mut state, uid)?;
        self.0.disk.confirm().map_err(disk)
    }

    pub async fn revert(&self, uid: u32) -> Result<(), Failure> {
        let mut state = self.0.state.lock().await;
        let waiting = Self::take(&mut state, uid)?;
        self.put_back(&waiting.interface).await
    }
}

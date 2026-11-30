//! Where the list of every process comes from. The D-Bus service only knows this trait,
//! so the reader can be faked, as the firewall rules' can.
//!
//! Reading `/proc` is the documented exception in `AGENTS.md`: read-only, nothing
//! spawned. The TUI reads its own user's processes itself; the whole machine's list is
//! served from here, behind polkit.

use std::{fmt, future::Future, sync::Arc};

use sysdeck_core::host::process::{ProcFsProcesses, ProcessSnapshot, ProcessSource};
use tokio::runtime::Handle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessError(pub String);

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "could not read the processes: {}", self.0)
    }
}

impl std::error::Error for ProcessError {}

pub trait ProcessList {
    fn snapshot(&self) -> impl Future<Output = Result<ProcessSnapshot, ProcessError>> + Send;
}

/// Every process, read from `/proc`.
pub struct ProcFs {
    runtime: Handle,
    /// Kept between calls: it remembers what never changes while a process lives.
    source: Arc<ProcFsProcesses>,
}

impl ProcFs {
    /// `runtime` is the Tokio runtime that runs the blocking reads.
    ///
    /// It is passed in, not looked up, because zbus runs interface methods on its own
    /// executor, outside any Tokio context, where `spawn_blocking` panics.
    pub fn new(runtime: Handle) -> Self {
        Self::with_source(runtime, ProcFsProcesses::new())
    }

    pub fn with_source(runtime: Handle, source: ProcFsProcesses) -> Self {
        Self {
            runtime,
            source: Arc::new(source),
        }
    }
}

impl ProcessList for ProcFs {
    async fn snapshot(&self) -> Result<ProcessSnapshot, ProcessError> {
        let source = Arc::clone(&self.source);
        self.runtime
            .spawn_blocking(move || source.snapshot())
            .await
            .map_err(|e| ProcessError(e.to_string()))?
            .map_err(ProcessError)
    }
}

#[cfg(test)]
mod tests;

//! What the process view needs to send a signal: which process, how, and what came of it.

use sysdeck_core::host::{
    process::ProcessUsage,
    signal::{self, Signal, SignalError},
};

/// The process a signal is for. Its start time is what tells it from a later process
/// that gets the same pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub pid: u32,
    pub start_ticks: u64,
    pub name: String,
}

impl Target {
    /// The target for acting on `usage`.
    pub fn of(usage: &ProcessUsage) -> Self {
        Self {
            pid: usage.process.pid,
            start_ticks: usage.process.start_ticks,
            name: usage.process.name.clone(),
        }
    }
}

/// Sends signals. The program uses the kernel; the tests use a fake.
pub trait SignalSender: Send {
    fn send(&self, target: &Target, signal: Signal) -> Result<(), SignalError>;
}

/// Signals through the kernel, to the processes the user may signal.
pub struct Kernel;

impl SignalSender for Kernel {
    fn send(&self, target: &Target, signal: Signal) -> Result<(), SignalError> {
        signal::send(target.pid, target.start_ticks, signal)
    }
}

#[cfg(test)]
mod tests;

/// What came of the last signal, shown above the table until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub target: Target,
    pub signal: Signal,
    pub result: Result<(), SignalError>,
}

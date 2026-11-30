//! How a signal reaches a process. The D-Bus service only knows this trait, so the
//! kernel can be replaced by a fake in the tests.

use sysdeck_core::host::signal::{self, Signal, SignalError};

pub trait Signaller {
    /// Sends `signal` to the process `pid` that started at `start_ticks`, if it still is
    /// that process.
    fn send(&self, pid: u32, start_ticks: u64, signal: Signal) -> Result<(), SignalError>;
}

/// The kernel: `pidfd_send_signal`, with the checks of [`signal::send`].
pub struct Kernel;

impl Signaller for Kernel {
    fn send(&self, pid: u32, start_ticks: u64, signal: Signal) -> Result<(), SignalError> {
        signal::send(pid, start_ticks, signal)
    }
}

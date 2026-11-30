//! How a niceness reaches a process. The D-Bus service only knows this trait, so the
//! kernel can be replaced by a fake in the tests.

use sysdeck_core::host::priority::{self, Nice, PriorityError};

pub trait Reprioritizer {
    /// Gives the process `pid` that started at `start_ticks` the niceness `nice`, if it
    /// still is that process.
    fn set(&self, pid: u32, start_ticks: u64, nice: Nice) -> Result<(), PriorityError>;
}

/// The kernel: `setpriority`, with the checks of [`priority::set_nice`].
pub struct Kernel;

impl Reprioritizer for Kernel {
    fn set(&self, pid: u32, start_ticks: u64, nice: Nice) -> Result<(), PriorityError> {
        priority::set_nice(pid, start_ticks, nice)
    }
}

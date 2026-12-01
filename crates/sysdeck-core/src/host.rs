//! Machine-wide figures (per-core CPU, memory, load, uptime) for the Tasks panel's
//! htop-style meters.
//!
//! Neither systemd nor D-Bus offers these, so they are read from `/proc`, read-only
//! and without spawning anything. This is the documented exception in `AGENTS.md`;
//! it sits behind [`HostSource`] so it can be replaced.

mod cpu;
pub mod net;
mod parse;
pub mod pressure;
pub mod priority;
mod proc;
pub mod process;
pub mod signal;

use std::time::Duration;

pub use cpu::CoreSampler;
pub use net::{InterfaceCounters, InterfaceUsage};
pub use pressure::Pressure;
pub use proc::ProcHost;

/// Cumulative CPU time of one core, in clock ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// Memory and swap, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryInfo {
    pub total: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

impl MemoryInfo {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn swap_used(&self) -> u64 {
        self.swap_total.saturating_sub(self.swap_free)
    }
}

/// The 1, 5 and 15 minute load averages.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LoadAverage {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
}

/// One reading of the machine, before CPU percentages can be derived.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HostSnapshot {
    pub cores: Vec<CpuTimes>,
    pub memory: MemoryInfo,
    pub load: LoadAverage,
    pub uptime: Duration,
    pub pressure: Pressure,
    pub net: Vec<InterfaceCounters>,
}

/// What the meters show. `cores` holds the use of each core since the previous
/// reading, where 100 is the whole core; `None` until a second reading exists.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HostUsage {
    pub cores: Vec<Option<f64>>,
    pub memory: MemoryInfo,
    pub load: LoadAverage,
    pub uptime: Duration,
    pub pressure: Pressure,
    pub net: Vec<InterfaceUsage>,
}

/// Where the machine's figures come from.
pub trait HostSource: Send + 'static {
    fn snapshot(&self) -> Result<HostSnapshot, String>;
}

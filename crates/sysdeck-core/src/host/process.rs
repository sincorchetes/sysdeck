//! Per-process figures for the Tasks panel's process view, read from `/proc/<pid>`.
//!
//! This is the documented exception in `AGENTS.md`: read-only, no spawned process,
//! behind [`ProcessSource`] so it can be replaced.

mod bounded;
pub mod parse;
mod reader;
mod sampler;

pub use reader::ProcFsProcesses;
pub use sampler::ProcessSampler;

/// One process as read from `/proc`, before its CPU percentage can be derived.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RawProcess {
    pub pid: u32,
    pub parent: u32,
    /// The short name (`comm`).
    pub name: String,
    /// The full command line; `[name]` for kernel threads, which have none.
    pub command: String,
    pub state: char,
    pub threads: u32,
    pub user: String,
    /// User plus system CPU time so far, in clock ticks.
    pub cpu_ticks: u64,
    /// When the process started, in ticks since boot. With the pid it identifies it,
    /// since pids are reused.
    pub start_ticks: u64,
    /// The scheduling niceness, -20 to 19: the higher, the more it yields the CPU.
    pub nice: i32,
    pub resident_bytes: u64,
    /// The systemd service or scope it runs in, if any.
    pub unit: Option<String>,
    /// The cgroup it runs in, such as `/system.slice/sshd.service`; empty when unknown.
    /// With it the process is placed in the tree of cgroups.
    pub cgroup: String,
    /// What it has read from and written to the storage; `None` when `/proc/<pid>/io`
    /// cannot be read, which is every process of another user: only the owner may.
    pub io: Option<IoCounters>,
}

/// Bytes a process has made the disks move since it started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IoCounters {
    pub read_bytes: u64,
    pub write_bytes: u64,
}

/// How fast a process reads from and writes to the storage, in bytes a second.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IoRate {
    pub read: f64,
    pub write: f64,
}

impl IoRate {
    /// Both directions together.
    pub fn total(self) -> f64 {
        self.read + self.write
    }
}

/// Every process plus the CPU time the whole machine has had, to scale percentages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProcessSnapshot {
    pub processes: Vec<RawProcess>,
    /// Ticks of all cores together, busy and idle.
    pub machine_ticks: u64,
    pub cores: usize,
}

/// A process with its use of the CPU since the previous reading.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProcessUsage {
    pub process: RawProcess,
    /// 100 is one whole core, as in htop; `None` for a process seen for the first time.
    pub cpu_percent: Option<f64>,
    /// `None` for a process seen for the first time, or whose I/O cannot be read.
    pub io_rate: Option<IoRate>,
}

/// Where the processes come from.
pub trait ProcessSource: Send + 'static {
    fn snapshot(&self) -> Result<ProcessSnapshot, String>;
}

//! What the background jobs tell the panel, and what the table can show.

use sysdeck_core::{
    host::{HostUsage, process::ProcessUsage},
    usage::UnitUsage,
};

use crate::{
    cgroup_job::CgroupReading, nice::NiceOutcome, scope::ScopeReport, signals::Outcome,
    unit_action::UnitOutcome,
};

/// What the background jobs tell the panel. A message always travels in a `Box<dyn Any>`,
/// so the size of the largest variant (the machine's meters) costs nothing more.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Message {
    Usage(Result<Vec<UnitUsage>, String>),
    /// The tree of cgroups: every running unit that owns one.
    Cgroups(Result<CgroupReading, String>),
    Host(Result<HostUsage, String>),
    Processes(Result<Vec<ProcessUsage>, String>),
    /// The process job changed which processes it reads, or fell back to the user's own.
    Scope(ScopeReport),
    /// What came of a signal that went through the signals service.
    Signalled(Outcome),
    /// What came of a niceness that went through the priority service.
    Reprioritized(NiceOutcome),
    /// What came of an action on a unit, asked of systemd.
    UnitActed(UnitOutcome),
}

/// What the table shows: the systemd services, every process, or the tree of cgroups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Services,
    Processes,
    Cgroups,
}

impl View {
    /// What `Tab` shows: the services and the processes take turns, and the tree of
    /// cgroups (reached with `c`) goes back to the services.
    pub fn tabbed(self) -> View {
        match self {
            View::Services => View::Processes,
            View::Processes | View::Cgroups => View::Services,
        }
    }
}

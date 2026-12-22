//! What the profile says about a machine.

use sysdeck_libvirt::DomainUuid;

use crate::pin::DiskPin;

/// The machines of a profile: more is not a list somebody wrote for backups.
pub const MAX_DOMAINS: usize = 64;

/// What to do when the machine cannot be frozen for a reason that may be passing: the agent is not
/// there, or the machine is not the one that was pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnAgentFailure {
    /// The run goes on and the machine is recorded as crash-consistent.
    #[default]
    Continue,
    /// The run fails.
    Abort,
}

/// One machine of the profile, pinned when the profile was applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub uuid: DomainUuid,
    /// The pin of its disks then: if it differs right before the freeze, the machine is not
    /// what the administrator saw (an edit of memory or of a network card does not change it).
    pub pin: DiskPin,
    pub on_agent_failure: OnAgentFailure,
    /// Freeze it even when some of its disks are not on a volume of the run: what is on the run is
    /// consistent in itself, and the run says so.
    pub accept_inconsistent: bool,
}

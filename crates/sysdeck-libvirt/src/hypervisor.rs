//! The trait the Machines panel is written against, and that every transport implements.

use crate::action::Action;
use crate::console::Console;
use crate::error::HvError;
use crate::info::{DomainInfo, DomainStats};
use crate::pin::Verified;
use crate::uuid::DomainUuid;
use crate::xml::{DomainXml, XmlKind};
use sysdeck_machine_spec::Connection;

/// What a transport can do beyond the common calls. A call it cannot make answers
/// `HvError::Unsupported`; the panel reads this first, so it never offers what is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// A serial console as a stream (the RPC client only: libvirt-dbus has no `OpenConsole`).
    pub console: bool,
    /// All domains' counters in one call.
    pub bulk_stats: bool,
}

/// One connection of libvirt (`qemu:///session` or `qemu:///system`), never both: the panel
/// keeps one `Hypervisor` for each and never mixes them.
///
/// The trait grows with the build steps of `docs/design/machines.md`, and each new call is in
/// the contract suite (`crate::contract`) before a transport writes it. Calls are blocking; the
/// panel runs them in a job.
pub trait Hypervisor: Send + Sync {
    fn connection(&self) -> Connection;

    fn capabilities(&self) -> Capabilities;

    /// Every domain of the connection, sorted by uuid, at most `MAX_DOMAINS`. One bad element
    /// fails the whole list with an error; a list is never shown half.
    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError>;

    /// One domain, read now. `HvError::NotFound` if the uuid is no longer defined. What an
    /// action reads right before it acts (`crate::pin::verify`).
    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError>;

    /// The XML of a domain. `HvError::NotFound` if the uuid is no longer defined.
    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError>;

    /// The counters of every active domain (one with a guest in memory), sorted by uuid.
    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError>;

    /// Changes the life of a machine. A [`Verified`] is the only way in: it was checked against
    /// the live machine by `crate::pin::verify` a moment ago, so what the user confirmed is
    /// what is changed. Call `crate::pin::act`, which does both.
    fn apply(&self, verified: &Verified) -> Result<(), HvError>;

    /// The serial console of a machine that runs, as bytes. Only a transport that has the
    /// capability (`Capabilities::console`) offers it; the others say `Unsupported`.
    fn open_console(&self, uuid: DomainUuid) -> Result<Console, HvError> {
        let _ = uuid;
        Err(HvError::Unsupported("console"))
    }
}

/// A call as a backend saw it. The fakes record these so that a suite can say what a refused or
/// failed request did **not** do: after a refusal no [`Call::changes`] call is among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    ListDomains,
    Domain(DomainUuid),
    DomainXml(DomainUuid, XmlKind),
    DomainStats,
    Act(DomainUuid, Action),
}

impl Call {
    /// Does it change anything on the host?
    pub fn changes(&self) -> bool {
        matches!(self, Self::Act(..))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_act_changes_something() {
        let uuid = DomainUuid::from_bytes([1; 16]).unwrap();
        for call in [
            Call::ListDomains,
            Call::Domain(uuid),
            Call::DomainXml(uuid, XmlKind::Live),
            Call::DomainStats,
        ] {
            assert!(!call.changes(), "{call:?}");
        }
        assert!(Call::Act(uuid, Action::Start).changes());
    }
}

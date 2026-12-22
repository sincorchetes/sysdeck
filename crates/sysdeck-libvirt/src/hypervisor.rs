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
    /// `FSFreeze` and `FSThaw` through the guest agent (the RPC client of the system connection).
    pub guest_freeze: bool,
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

    /// Asks the agent inside the guest to freeze its file systems, so that a snapshot of the volume
    /// that holds its disks is consistent for the guest. Gives the number of file systems frozen.
    ///
    /// Only a transport with `Capabilities::guest_freeze` offers it. It is **not** an action of the
    /// user (no pin, no confirmation): whoever calls it pins what it needs and **must thaw**, also
    /// after an error. Freezing a guest that is frozen already is not an error.
    /// `HvError::Guest(NotRunning)` if no guest is in memory, `Guest(AgentUnavailable)` if its agent
    /// does not answer; nothing is frozen then.
    fn freeze_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        let _ = uuid;
        Err(HvError::Unsupported("guest_freeze"))
    }

    /// Thaws what [`Hypervisor::freeze_guest`] froze; gives the number of file systems thawed.
    /// Thawing a guest that is not frozen is not an error. `Guest(AgentUnavailable)` if the agent
    /// does not answer: the guest may **still be frozen**, which the caller must not forget.
    fn thaw_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        let _ = uuid;
        Err(HvError::Unsupported("guest_freeze"))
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
    FreezeGuest(DomainUuid),
    ThawGuest(DomainUuid),
}

impl Call {
    /// Does it change anything on the host?
    pub fn changes(&self) -> bool {
        matches!(
            self,
            Self::Act(..) | Self::FreezeGuest(_) | Self::ThawGuest(_)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A transport that offers only what the trait requires.
    struct Bare;

    impl Hypervisor for Bare {
        fn connection(&self) -> Connection {
            Connection::System
        }
        fn capabilities(&self) -> Capabilities {
            Capabilities {
                console: false,
                bulk_stats: false,
                guest_freeze: false,
            }
        }
        fn list_domains(&self) -> Result<Vec<crate::info::DomainInfo>, HvError> {
            Err(HvError::NotFound)
        }
        fn domain(&self, _: DomainUuid) -> Result<crate::info::DomainInfo, HvError> {
            Err(HvError::NotFound)
        }
        fn domain_xml(&self, _: DomainUuid, _: XmlKind) -> Result<DomainXml, HvError> {
            Err(HvError::NotFound)
        }
        fn domain_stats(&self) -> Result<Vec<crate::info::DomainStats>, HvError> {
            Err(HvError::NotFound)
        }
        fn apply(&self, _: &Verified) -> Result<(), HvError> {
            Err(HvError::NotFound)
        }
    }

    #[test]
    fn a_transport_that_does_not_say_otherwise_cannot_freeze_a_guest() {
        let uuid = DomainUuid::from_bytes([1; 16]).unwrap();
        assert_eq!(
            Bare.freeze_guest(uuid),
            Err(HvError::Unsupported("guest_freeze"))
        );
        assert_eq!(
            Bare.thaw_guest(uuid),
            Err(HvError::Unsupported("guest_freeze"))
        );
    }

    #[test]
    fn only_an_act_or_a_freeze_changes_something() {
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
        assert!(Call::FreezeGuest(uuid).changes());
        assert!(Call::ThawGuest(uuid).changes());
    }
}

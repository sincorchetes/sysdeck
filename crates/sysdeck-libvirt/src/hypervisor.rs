//! The trait the Machines panel is written against, and that every transport implements.

use crate::error::HvError;
use crate::info::{DomainInfo, DomainStats};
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

    /// The XML of a domain. `HvError::NotFound` if the uuid is no longer defined.
    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError>;

    /// The counters of every domain libvirt has some for (the running ones), sorted by uuid.
    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError>;
}

/// A call as a backend saw it. The fakes record these so that a suite can say what a refused or
/// failed request did **not** do. Every call of this step reads; the changing ones come with
/// step 7 and the suite then asserts that none was made after a refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    ListDomains,
    DomainXml(DomainUuid, XmlKind),
    DomainStats,
}

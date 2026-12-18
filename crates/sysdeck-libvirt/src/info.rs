//! What the panel knows of a domain: values that were checked, never the raw reply.

use crate::error::HvError;
use crate::limits::{MAX_MEMORY_KIB, MAX_NAME_CHARS, MAX_VCPUS};
use crate::state::DomainState;
use crate::text::SafeText;
use crate::uuid::DomainUuid;

/// One line of the list. Built only by [`DomainInfo::new`], so every field is inside its bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainInfo {
    uuid: DomainUuid,
    name: SafeText,
    state: DomainState,
    vcpus: u32,
    memory_kib: u64,
    autostart: bool,
    persistent: bool,
}

impl DomainInfo {
    /// `name` is untrusted text and is sanitized here; a domain with no vCPU or no memory, or
    /// with more than the bounds say, is a reply that is wrong.
    pub fn new(
        uuid: DomainUuid,
        name: &str,
        state: DomainState,
        vcpus: u32,
        memory_kib: u64,
        flags: Flags,
    ) -> Result<Self, HvError> {
        if vcpus == 0 || vcpus > MAX_VCPUS {
            return Err(HvError::Malformed("a number of virtual CPUs out of range"));
        }
        if memory_kib == 0 || memory_kib > MAX_MEMORY_KIB {
            return Err(HvError::Malformed("an amount of memory out of range"));
        }
        Ok(Self {
            uuid,
            name: SafeText::new(name, MAX_NAME_CHARS),
            state,
            vcpus,
            memory_kib,
            autostart: flags.autostart,
            persistent: flags.persistent,
        })
    }

    pub fn uuid(&self) -> DomainUuid {
        self.uuid
    }

    pub fn name(&self) -> &SafeText {
        &self.name
    }

    pub fn state(&self) -> DomainState {
        self.state
    }

    pub fn vcpus(&self) -> u32 {
        self.vcpus
    }

    pub fn memory_kib(&self) -> u64 {
        self.memory_kib
    }

    pub fn autostart(&self) -> bool {
        self.autostart
    }

    /// Defined on disk; a transient domain disappears when it stops.
    pub fn persistent(&self) -> bool {
        self.persistent
    }
}

/// The two flags of a domain, named so that a call cannot swap them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flags {
    pub autostart: bool,
    pub persistent: bool,
}

/// Counters of one domain from libvirt's bulk stats: totals since the start, the panel makes
/// rates of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainStats {
    pub uuid: DomainUuid,
    pub cpu_time_ns: u64,
    pub balloon_kib: Option<u64>,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uuid() -> DomainUuid {
        DomainUuid::from_bytes([7; 16]).unwrap()
    }

    const FLAGS: Flags = Flags {
        autostart: true,
        persistent: false,
    };

    fn info(name: &str, vcpus: u32, kib: u64) -> Result<DomainInfo, HvError> {
        DomainInfo::new(uuid(), name, DomainState::Running, vcpus, kib, FLAGS)
    }

    #[test]
    fn the_fields_are_what_was_given() {
        let i = info("dev", 4, 8 * 1024 * 1024).unwrap();
        assert_eq!(i.uuid(), uuid());
        assert_eq!(i.name().as_str(), "dev");
        assert_eq!(i.state(), DomainState::Running);
        assert_eq!(i.vcpus(), 4);
        assert_eq!(i.memory_kib(), 8 * 1024 * 1024);
        assert!(i.autostart());
        assert!(!i.persistent());
    }

    #[test]
    fn the_name_is_sanitized_and_bounded() {
        let i = info("a\u{1b}b", 1, 1).unwrap();
        assert_eq!(i.name().as_str(), "a\u{FFFD}b");
        let long = "n".repeat(MAX_NAME_CHARS + 1);
        let i = info(&long, 1, 1).unwrap();
        assert_eq!(i.name().as_str().chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn vcpus_are_bounded_at_both_ends() {
        assert!(info("a", 0, 1).is_err());
        assert!(info("a", 1, 1).is_ok());
        assert!(info("a", MAX_VCPUS, 1).is_ok());
        assert!(info("a", MAX_VCPUS + 1, 1).is_err());
    }

    #[test]
    fn memory_is_bounded_at_both_ends() {
        assert!(info("a", 1, 0).is_err());
        assert!(info("a", 1, 1).is_ok());
        assert!(info("a", 1, MAX_MEMORY_KIB).is_ok());
        assert!(info("a", 1, MAX_MEMORY_KIB + 1).is_err());
    }
}

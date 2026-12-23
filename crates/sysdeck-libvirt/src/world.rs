//! What a fake libvirt holds, as raw data. The fake of this crate, the fake `org.libvirt` on a
//! private bus and the fake RPC server all serve the same `World`, so one contract suite can
//! compare them.

use crate::action::Action;
use crate::error::{GuestFault, HvError};
use crate::state::DomainState;
use crate::wire::{RawDomain, RawStats};

/// What libvirt answered to a second `FSFreeze` (measured in the VM test of the backups): the
/// agent disables the command while the guest is frozen.
pub const ALREADY_FROZEN: &str =
    "Command guest-fsfreeze-freeze has been disabled: the command is not allowed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldDomain {
    pub raw: RawDomain,
    pub xml_inactive: Vec<u8>,
    pub xml_live: Vec<u8>,
    pub stats: RawStats,
    /// What the guest prints on its serial console, then the console ends.
    pub console: Vec<u8>,
    /// Does the agent inside the guest answer?
    pub agent: bool,
    /// Are the file systems of the guest frozen now?
    pub frozen: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct World {
    pub domains: Vec<WorldDomain>,
}

/// The `index`-th uuid of the samples: valid, never nil, in lower case.
pub fn sample_uuid(index: usize) -> String {
    format!("10000000-0000-0000-0000-{:012x}", index + 1)
}

impl WorldDomain {
    /// What a libvirt does to a machine for `action`; `false` when it is not valid in the state
    /// the machine is in now (libvirt answers an error). A state that is not libvirt's refuses.
    pub fn perform(&mut self, action: Action) -> bool {
        let Ok(state) = DomainState::from_code(self.raw.state) else {
            return false;
        };
        if !action.allowed_in(state) {
            return false;
        }
        match action {
            Action::Start | Action::Reboot | Action::Resume => self.raw.state = 1,
            Action::Shutdown | Action::ForceOff => self.raw.state = 5,
            Action::Suspend => self.raw.state = 3,
            Action::Autostart(on) => self.raw.autostart = on,
        }
        true
    }

    /// Whether a guest is there for the agent to answer: only a running one (libvirt 12.8.0,
    /// `qemuDomainAgentAvailable`: paused and the rest answer "domain is not running").
    fn has_guest(&self) -> bool {
        self.raw.state == 1
    }

    /// What `FSFreeze` does: the number of file systems frozen (one here). A guest that is frozen
    /// already is an **error**, as measured against a real libvirtd and `qemu-ga` (the agent
    /// disables the command while frozen), never `0`.
    pub fn freeze(&mut self) -> Result<u32, HvError> {
        if !self.has_guest() {
            return Err(HvError::Guest(GuestFault::NotRunning));
        }
        if !self.agent {
            return Err(HvError::Guest(GuestFault::AgentUnavailable));
        }
        if self.frozen {
            return Err(HvError::failed(ALREADY_FROZEN));
        }
        self.frozen = true;
        Ok(1)
    }

    /// What `FSThaw` does. A guest that is gone has nothing frozen any more, but the call says so.
    pub fn thaw(&mut self) -> Result<u32, HvError> {
        if !self.has_guest() {
            self.frozen = false;
            return Err(HvError::Guest(GuestFault::NotRunning));
        }
        if !self.agent {
            return Err(HvError::Guest(GuestFault::AgentUnavailable));
        }
        Ok(u32::from(std::mem::replace(&mut self.frozen, false)))
    }

    /// The counters, always under the uuid of the domain itself: a real libvirt cannot say
    /// counters of one domain under another's uuid.
    pub fn raw_stats(&self) -> RawStats {
        RawStats {
            uuid: self.raw.uuid.clone(),
            ..self.stats.clone()
        }
    }

    /// A shut-off domain whose XML names itself; `index` makes the uuid and the name.
    pub fn sample(index: usize) -> Self {
        let uuid = sample_uuid(index);
        let name = format!("vm{index}");
        // A small but complete domain, so that what reads it (the panel) has something to show.
        let body = format!(
            "<name>{name}</name><uuid>{uuid}</uuid><memory unit='KiB'>2097152</memory>\
             <vcpu>2</vcpu><os><type arch='x86_64' machine='q35'>hvm</type></os>\
             <devices><video><model type='virtio'/></video></devices>"
        );
        let xml_inactive = format!("<domain type='kvm'>{body}</domain>");
        let xml_live = format!("<domain type='kvm' id='{index}'>{body}</domain>");
        Self {
            raw: RawDomain {
                uuid: uuid.clone(),
                name,
                state: 5,
                vcpus: 2,
                memory_kib: 2 * 1024 * 1024,
                autostart: false,
                persistent: true,
            },
            xml_inactive: xml_inactive.into_bytes(),
            xml_live: xml_live.into_bytes(),
            stats: RawStats {
                uuid,
                cpu_time_ns: 1_000_000 * (index as u64 + 1),
                balloon_kib: Some(1024 * 1024),
                disk_read_bytes: 4096 * (index as u64 + 1),
                disk_write_bytes: 8192 * (index as u64 + 1),
                net_rx_bytes: 100 * (index as u64 + 1),
                net_tx_bytes: 200 * (index as u64 + 1),
            },
            console: Vec::new(),
            agent: true,
            frozen: false,
        }
    }
}

impl World {
    /// `count` sample domains.
    pub fn sample(count: usize) -> Self {
        Self {
            domains: (0..count).map(WorldDomain::sample).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_moves_the_machine_to_the_state_libvirt_would() {
        let mut d = WorldDomain::sample(0);
        assert!(d.perform(Action::Start) && d.raw.state == 1);
        assert!(d.perform(Action::Suspend) && d.raw.state == 3);
        assert!(d.perform(Action::Resume) && d.raw.state == 1);
        assert!(d.perform(Action::Reboot) && d.raw.state == 1);
        assert!(d.perform(Action::Shutdown) && d.raw.state == 5);
        assert!(d.perform(Action::Start) && d.perform(Action::ForceOff) && d.raw.state == 5);
        assert!(d.perform(Action::Autostart(true)) && d.raw.autostart);
        assert!(d.perform(Action::Autostart(false)) && !d.raw.autostart);
    }

    #[test]
    fn an_action_that_is_not_valid_in_the_state_changes_nothing() {
        let mut d = WorldDomain::sample(0);
        let before = d.clone();
        assert!(!d.perform(Action::Shutdown));
        assert!(!d.perform(Action::Resume));
        assert_eq!(d, before);
        d.raw.state = 99;
        assert!(!d.perform(Action::Autostart(true)));
        assert!(!d.raw.autostart);
    }

    #[test]
    fn a_running_guest_freezes_and_thaws_and_says_how_many() {
        let mut d = WorldDomain::sample(0);
        d.raw.state = 1;
        assert_eq!(d.freeze(), Ok(1));
        assert!(d.frozen);
        assert_eq!(d.freeze(), Err(HvError::failed(ALREADY_FROZEN)));
        assert!(d.frozen, "a refused second freeze leaves it frozen");
        assert_eq!(d.thaw(), Ok(1));
        assert!(!d.frozen);
        assert_eq!(d.thaw(), Ok(0));
    }

    #[test]
    fn a_guest_that_cannot_answer_is_not_frozen_and_does_not_thaw() {
        let mut d = WorldDomain::sample(0);
        assert_eq!(d.freeze(), Err(HvError::Guest(GuestFault::NotRunning)));
        d.raw.state = 1;
        d.agent = false;
        assert_eq!(
            d.freeze(),
            Err(HvError::Guest(GuestFault::AgentUnavailable))
        );
        assert!(!d.frozen);
        d.frozen = true;
        assert_eq!(d.thaw(), Err(HvError::Guest(GuestFault::AgentUnavailable)));
        assert!(d.frozen, "the guest may still be frozen");
    }

    #[test]
    fn only_a_running_guest_has_an_agent_to_ask() {
        for state in [0, 2, 3, 4, 5, 6, 7] {
            let mut d = WorldDomain::sample(0);
            d.raw.state = state;
            assert_eq!(
                d.freeze(),
                Err(HvError::Guest(GuestFault::NotRunning)),
                "{state}"
            );
        }
    }

    #[test]
    fn a_guest_that_went_away_has_nothing_frozen() {
        let mut d = WorldDomain::sample(0);
        d.frozen = true;
        assert_eq!(d.thaw(), Err(HvError::Guest(GuestFault::NotRunning)));
        assert!(!d.frozen);
    }

    #[test]
    fn samples_are_distinct_and_valid() {
        let world = World::sample(3);
        assert_eq!(world.domains.len(), 3);
        let uuids: Vec<&str> = world.domains.iter().map(|d| d.raw.uuid.as_str()).collect();
        assert_ne!(uuids[0], uuids[1]);
        for d in &world.domains {
            assert!(d.raw.clone().into_info().is_ok());
            assert!(d.stats.clone().into_stats().is_ok());
            assert!(
                String::from_utf8(d.xml_inactive.clone())
                    .unwrap()
                    .contains(&d.raw.uuid)
            );
            assert_ne!(d.xml_inactive, d.xml_live);
        }
        assert_eq!(World::sample(0), World::default());
    }
}

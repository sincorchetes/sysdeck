//! What a fake libvirt holds, as raw data. The fake of this crate, the fake `org.libvirt` on a
//! private bus and the fake RPC server all serve the same `World`, so one contract suite can
//! compare them.

use crate::action::Action;
use crate::state::DomainState;
use crate::wire::{RawDomain, RawStats};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldDomain {
    pub raw: RawDomain,
    pub xml_inactive: Vec<u8>,
    pub xml_live: Vec<u8>,
    pub stats: RawStats,
    /// What the guest prints on its serial console, then the console ends.
    pub console: Vec<u8>,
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

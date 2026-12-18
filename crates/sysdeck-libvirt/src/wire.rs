//! The raw replies, as a transport reads them, and the one place where they become checked
//! types. Both transports and the fake call these functions, so what a malformed reply turns
//! into cannot drift between them (`docs/design/machines.md`, "The doubled transport risk").

use crate::error::HvError;
use crate::info::{DomainInfo, DomainStats, Flags};
use crate::limits::MAX_DOMAINS;
use crate::state::DomainState;
use crate::uuid::DomainUuid;

/// What a transport read about one domain, before any check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDomain {
    pub uuid: String,
    pub name: String,
    pub state: i32,
    pub vcpus: u32,
    pub memory_kib: u64,
    pub autostart: bool,
    pub persistent: bool,
}

impl RawDomain {
    /// Has a guest in memory (libvirt's "active" filter of a list). A state that is not one of
    /// libvirt's is not active.
    pub fn is_active(&self) -> bool {
        DomainState::from_code(self.state).is_ok_and(DomainState::is_active)
    }

    pub fn into_info(self) -> Result<DomainInfo, HvError> {
        DomainInfo::new(
            DomainUuid::parse(&self.uuid)?,
            &self.name,
            DomainState::from_code(self.state)?,
            self.vcpus,
            self.memory_kib,
            Flags {
                autostart: self.autostart,
                persistent: self.persistent,
            },
        )
    }
}

/// What a transport read of the bulk stats of one domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawStats {
    pub uuid: String,
    pub cpu_time_ns: u64,
    pub balloon_kib: Option<u64>,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
}

impl RawStats {
    pub fn into_stats(self) -> Result<DomainStats, HvError> {
        if self
            .balloon_kib
            .is_some_and(|k| k > crate::limits::MAX_MEMORY_KIB)
        {
            return Err(HvError::Malformed("a balloon larger than any machine"));
        }
        Ok(DomainStats {
            uuid: DomainUuid::parse(&self.uuid)?,
            cpu_time_ns: self.cpu_time_ns,
            balloon_kib: self.balloon_kib,
            disk_read_bytes: self.disk_read_bytes,
            disk_write_bytes: self.disk_write_bytes,
            net_rx_bytes: self.net_rx_bytes,
            net_tx_bytes: self.net_tx_bytes,
        })
    }
}

/// The count of a reply is checked **before** one element is read or allocated for.
pub fn check_domain_count(count: usize) -> Result<(), HvError> {
    if count > MAX_DOMAINS {
        return Err(HvError::TooMany {
            what: "domains",
            limit: MAX_DOMAINS,
        });
    }
    Ok(())
}

/// The whole list, or an error: a list with one bad element is not shown half.
pub fn domains(raw: Vec<RawDomain>) -> Result<Vec<DomainInfo>, HvError> {
    check_domain_count(raw.len())?;
    let mut list = raw
        .into_iter()
        .map(RawDomain::into_info)
        .collect::<Result<Vec<_>, _>>()?;
    reject_repeats(list.iter().map(DomainInfo::uuid))?;
    list.sort_by_key(DomainInfo::uuid);
    Ok(list)
}

/// The stats of every domain, or an error.
pub fn stats(raw: Vec<RawStats>) -> Result<Vec<DomainStats>, HvError> {
    check_domain_count(raw.len())?;
    let mut list = raw
        .into_iter()
        .map(RawStats::into_stats)
        .collect::<Result<Vec<_>, _>>()?;
    reject_repeats(list.iter().map(|s| s.uuid))?;
    list.sort_by_key(|s| s.uuid);
    Ok(list)
}

fn reject_repeats(uuids: impl Iterator<Item = DomainUuid>) -> Result<(), HvError> {
    let mut seen = std::collections::HashSet::new();
    for uuid in uuids {
        if !seen.insert(uuid) {
            return Err(HvError::Malformed("the same uuid twice"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(n: u8) -> RawDomain {
        RawDomain {
            uuid: format!("00000000-0000-0000-0000-0000000000{n:02x}"),
            name: format!("vm{n}"),
            state: 5,
            vcpus: 2,
            memory_kib: 1024,
            autostart: false,
            persistent: true,
        }
    }

    #[test]
    fn only_a_known_state_with_a_guest_is_active() {
        for (state, active) in [
            (0, false),
            (1, true),
            (3, true),
            (5, false),
            (7, true),
            (99, false),
            (-1, false),
        ] {
            let mut d = raw(1);
            d.state = state;
            assert_eq!(d.is_active(), active, "{state}");
        }
    }

    #[test]
    fn a_good_list_is_sorted_by_uuid() {
        let list = domains(vec![raw(3), raw(1), raw(2)]).unwrap();
        let names: Vec<&str> = list.iter().map(|d| d.name().as_str()).collect();
        assert_eq!(names, ["vm1", "vm2", "vm3"]);
    }

    #[test]
    fn the_count_bound_is_exact() {
        let many = |n: usize| {
            (0..n)
                .map(|i| RawDomain {
                    uuid: format!("10000000-0000-0000-0000-{i:012x}"),
                    ..raw(1)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(domains(many(MAX_DOMAINS)).unwrap().len(), MAX_DOMAINS);
        assert!(matches!(
            domains(many(MAX_DOMAINS + 1)),
            Err(HvError::TooMany {
                limit: MAX_DOMAINS,
                ..
            })
        ));
        assert!(check_domain_count(MAX_DOMAINS).is_ok());
        assert!(check_domain_count(MAX_DOMAINS + 1).is_err());
    }

    #[test]
    fn one_bad_element_fails_the_whole_list() {
        let mut bad = raw(2);
        bad.state = 42;
        assert!(domains(vec![raw(1), bad]).is_err());
        let mut bad = raw(2);
        bad.uuid = "nope".into();
        assert!(domains(vec![raw(1), bad]).is_err());
    }

    #[test]
    fn the_same_uuid_twice_is_malformed() {
        assert!(matches!(
            domains(vec![raw(1), raw(1)]),
            Err(HvError::Malformed(_))
        ));
    }

    fn raw_stats(n: u8) -> RawStats {
        RawStats {
            uuid: raw(n).uuid,
            cpu_time_ns: 1,
            balloon_kib: Some(2),
            disk_read_bytes: 3,
            disk_write_bytes: 4,
            net_rx_bytes: 5,
            net_tx_bytes: 6,
        }
    }

    #[test]
    fn stats_carry_every_counter() {
        let s = stats(vec![raw_stats(2), raw_stats(1)]).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].uuid.to_string(), raw(1).uuid);
        assert_eq!(
            (s[0].cpu_time_ns, s[0].balloon_kib, s[0].disk_read_bytes),
            (1, Some(2), 3)
        );
        assert_eq!(
            (s[0].disk_write_bytes, s[0].net_rx_bytes, s[0].net_tx_bytes),
            (4, 5, 6)
        );
    }

    #[test]
    fn bad_stats_are_errors() {
        let mut huge = raw_stats(1);
        huge.balloon_kib = Some(crate::limits::MAX_MEMORY_KIB + 1);
        assert!(stats(vec![huge]).is_err());
        let mut edge = raw_stats(1);
        edge.balloon_kib = Some(crate::limits::MAX_MEMORY_KIB);
        assert!(stats(vec![edge]).is_ok());
        let mut bad = raw_stats(1);
        bad.uuid = "x".into();
        assert!(stats(vec![bad]).is_err());
        assert!(stats(vec![raw_stats(1), raw_stats(1)]).is_err());
        assert!(stats(vec![raw_stats(1); MAX_DOMAINS + 1]).is_err());
    }
}

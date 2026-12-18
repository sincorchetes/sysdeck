//! The cases about the list of domains and about a libvirt that is not there.

use super::{Harness, expect_err, uuid_of};
use crate::error::HvError;
use crate::hypervisor::{Call, Hypervisor};
use crate::limits::MAX_DOMAINS;
use crate::state::DomainState;
use crate::world::{World, WorldDomain};
use sysdeck_machine_spec::Connection;

fn session() -> Connection {
    Connection::Session
}

pub fn list_gives_every_domain<H: Harness>() {
    let mut world = World::sample(3);
    world.domains[1].raw.state = 1;
    world.domains[1].raw.autostart = true;
    world.domains[2].raw.persistent = false;
    let harness = H::start(session(), world.clone());
    let list = harness.hypervisor().list_domains().unwrap();
    assert_eq!(list.len(), 3);
    for (info, domain) in list.iter().zip(&world.domains) {
        assert_eq!(info.uuid().to_string(), domain.raw.uuid);
        assert_eq!(info.name().as_str(), domain.raw.name);
        assert_eq!(info.vcpus(), domain.raw.vcpus);
        assert_eq!(info.memory_kib(), domain.raw.memory_kib);
        assert_eq!(info.autostart(), domain.raw.autostart);
        assert_eq!(info.persistent(), domain.raw.persistent);
    }
    assert_eq!(list[0].state(), DomainState::ShutOff);
    assert_eq!(list[1].state(), DomainState::Running);
}

pub fn list_is_sorted_by_uuid_and_stable<H: Harness>() {
    let mut world = World::sample(4);
    world.domains.reverse();
    let harness = H::start(session(), world);
    let first = harness.hypervisor().list_domains().unwrap();
    let uuids: Vec<_> = first.iter().map(|d| d.uuid()).collect();
    let mut sorted = uuids.clone();
    sorted.sort();
    assert_eq!(uuids, sorted);
    assert_eq!(harness.hypervisor().list_domains().unwrap(), first);
}

pub fn list_of_none_is_empty<H: Harness>() {
    let harness = H::start(session(), World::default());
    assert!(harness.hypervisor().list_domains().unwrap().is_empty());
}

pub fn list_sanitizes_hostile_names<H: Harness>() {
    let mut world = World::sample(1);
    world.domains[0].raw.name = "evil\u{1b}]52;c;AAAA\u{7}\u{202E}name".into();
    let harness = H::start(session(), world);
    let list = harness.hypervisor().list_domains().unwrap();
    let shown = list[0].name().as_str();
    assert!(!shown.chars().any(|c| c.is_control()));
    assert!(!shown.contains('\u{202E}'));
    assert!(shown.contains("evil") && shown.contains("name"));
}

fn many(count: usize) -> World {
    World {
        domains: (0..count).map(WorldDomain::sample).collect(),
    }
}

pub fn list_accepts_exactly_the_bound<H: Harness>() {
    let harness = H::start(session(), many(MAX_DOMAINS));
    assert_eq!(
        harness.hypervisor().list_domains().unwrap().len(),
        MAX_DOMAINS
    );
}

pub fn list_refuses_more_than_the_bound<H: Harness>() {
    let harness = H::start(session(), many(MAX_DOMAINS + 1));
    let error = expect_err(harness.hypervisor().list_domains());
    assert!(
        matches!(
            error,
            HvError::TooMany {
                limit: MAX_DOMAINS,
                ..
            }
        ),
        "{error:?}"
    );
}

pub fn list_refuses_a_bad_reply<H: Harness>() {
    let breaks: [fn(&mut WorldDomain); 6] = [
        |d| d.raw.state = 99,
        |d| d.raw.state = -1,
        |d| d.raw.uuid = "not-a-uuid".into(),
        |d| d.raw.uuid = "00000000-0000-0000-0000-000000000000".into(),
        |d| d.raw.vcpus = 0,
        |d| d.raw.memory_kib = 0,
    ];
    for apply in breaks {
        let mut world = World::sample(2);
        apply(&mut world.domains[1]);
        let harness = H::start(session(), world);
        let error = expect_err(harness.hypervisor().list_domains());
        assert!(matches!(error, HvError::Malformed(_)), "{error:?}");
    }
    let mut world = World::sample(2);
    world.domains[1] = world.domains[0].clone();
    let harness = H::start(session(), world);
    assert!(matches!(
        expect_err(harness.hypervisor().list_domains()),
        HvError::Malformed(_)
    ));
}

pub fn list_reports_the_connection<H: Harness>() {
    for connection in [Connection::Session, Connection::System] {
        let harness = H::start(connection, World::sample(1));
        assert_eq!(harness.hypervisor().connection(), connection);
    }
}

pub fn absent_service_is_unavailable<H: Harness>() {
    let harness = H::absent(session());
    let hv = harness.hypervisor();
    let uuid = uuid_of(&WorldDomain::sample(0));
    assert!(matches!(
        expect_err(hv.list_domains()),
        HvError::Unavailable(_)
    ));
    assert!(matches!(
        expect_err(hv.domain_xml(uuid, crate::xml::XmlKind::Inactive)),
        HvError::Unavailable(_)
    ));
    assert!(matches!(
        expect_err(hv.domain_stats()),
        HvError::Unavailable(_)
    ));
    assert_eq!(harness.calls(), Vec::<Call>::new());
}

//! The cases about the counters, and about what each read asks of the backend.

use super::{Harness, expect_err, uuid_of};
use crate::error::HvError;
use crate::hypervisor::{Call, Hypervisor};
use crate::limits::MAX_MEMORY_KIB;
use crate::world::World;
use crate::xml::XmlKind;
use sysdeck_machine_spec::Connection;

fn running(mut world: World) -> World {
    for domain in &mut world.domains {
        domain.raw.state = 1;
    }
    world
}

pub fn stats_are_only_for_active_domains<H: Harness>() {
    let mut world = World::sample(4);
    world.domains[0].raw.state = 1;
    world.domains[1].raw.state = 5;
    world.domains[2].raw.state = 3;
    world.domains[3].raw.state = 0;
    let harness = H::start(Connection::Session, world.clone());
    let stats = harness.hypervisor().domain_stats().unwrap();
    let mut asked: Vec<_> = stats.iter().map(|s| s.uuid).collect();
    asked.sort();
    let mut active = vec![uuid_of(&world.domains[0]), uuid_of(&world.domains[2])];
    active.sort();
    assert_eq!(asked, active);
}

pub fn stats_are_per_domain<H: Harness>() {
    let world = running(World::sample(3));
    let harness = H::start(Connection::Session, world.clone());
    let stats = harness.hypervisor().domain_stats().unwrap();
    assert_eq!(stats.len(), 3);
    for domain in &world.domains {
        let uuid = uuid_of(domain);
        let s = stats.iter().find(|s| s.uuid == uuid).unwrap();
        assert_eq!(s.cpu_time_ns, domain.stats.cpu_time_ns);
        assert_eq!(s.balloon_kib, domain.stats.balloon_kib);
        assert_eq!(s.disk_read_bytes, domain.stats.disk_read_bytes);
        assert_eq!(s.disk_write_bytes, domain.stats.disk_write_bytes);
        assert_eq!(s.net_rx_bytes, domain.stats.net_rx_bytes);
        assert_eq!(s.net_tx_bytes, domain.stats.net_tx_bytes);
    }
}

pub fn stats_refuse_a_bad_reply<H: Harness>() {
    let mut world = running(World::sample(2));
    world.domains[1].raw.uuid = "nope".into();
    let harness = H::start(Connection::Session, world);
    assert!(matches!(
        expect_err(harness.hypervisor().domain_stats()),
        HvError::Malformed(_)
    ));
    let mut world = running(World::sample(2));
    world.domains[1].stats.balloon_kib = Some(MAX_MEMORY_KIB + 1);
    let harness = H::start(Connection::Session, world);
    assert!(matches!(
        expect_err(harness.hypervisor().domain_stats()),
        HvError::Malformed(_)
    ));
}

pub fn reads_make_exactly_the_calls_asked<H: Harness>() {
    let world = running(World::sample(1));
    let uuid = uuid_of(&world.domains[0]);
    let harness = H::start(Connection::Session, world);
    assert_eq!(harness.calls(), Vec::<Call>::new());
    harness.hypervisor().list_domains().unwrap();
    harness
        .hypervisor()
        .domain_xml(uuid, XmlKind::Inactive)
        .unwrap();
    harness.hypervisor().domain_stats().unwrap();
    assert_eq!(
        harness.calls(),
        [
            Call::ListDomains,
            Call::DomainXml(uuid, XmlKind::Inactive),
            Call::DomainStats
        ]
    );
}

//! The cases about the XML of a domain.

use super::{Harness, expect_err, uuid_of};
use crate::error::HvError;
use crate::hypervisor::Hypervisor;
use crate::limits::MAX_XML_BYTES;
use crate::world::{World, WorldDomain};
use crate::xml::XmlKind;
use sysdeck_machine_spec::Connection;

fn start<H: Harness>(world: World) -> H {
    H::start(Connection::Session, world)
}

pub fn xml_has_an_inactive_and_a_live_text<H: Harness>() {
    let world = World::sample(2);
    let harness: H = start(world.clone());
    let hv = harness.hypervisor();
    for domain in &world.domains {
        let uuid = uuid_of(domain);
        let inactive = hv.domain_xml(uuid, XmlKind::Inactive).unwrap();
        let live = hv.domain_xml(uuid, XmlKind::Live).unwrap();
        assert_eq!(inactive.as_bytes(), domain.xml_inactive.as_slice());
        assert_eq!(live.as_bytes(), domain.xml_live.as_slice());
        assert_ne!(inactive.hash(), live.hash());
    }
}

pub fn xml_of_an_unknown_domain_is_not_found<H: Harness>() {
    let harness: H = start(World::sample(2));
    let stranger = uuid_of(&WorldDomain::sample(9));
    for kind in [XmlKind::Inactive, XmlKind::Live] {
        assert_eq!(
            expect_err(harness.hypervisor().domain_xml(stranger, kind)),
            HvError::NotFound
        );
    }
}

pub fn xml_of_an_undefined_domain_is_not_found<H: Harness>() {
    let world = World::sample(2);
    let harness: H = start(world.clone());
    let victim = uuid_of(&world.domains[0]);
    assert!(
        harness
            .hypervisor()
            .domain_xml(victim, XmlKind::Inactive)
            .is_ok()
    );
    harness.change_world(World {
        domains: world.domains[1..].to_vec(),
    });
    assert_eq!(
        expect_err(harness.hypervisor().domain_xml(victim, XmlKind::Inactive)),
        HvError::NotFound
    );
}

pub fn xml_hash_follows_an_edit<H: Harness>() {
    let world = World::sample(1);
    let harness: H = start(world.clone());
    let uuid = uuid_of(&world.domains[0]);
    let before = harness
        .hypervisor()
        .domain_xml(uuid, XmlKind::Inactive)
        .unwrap();
    assert_eq!(
        harness
            .hypervisor()
            .domain_xml(uuid, XmlKind::Inactive)
            .unwrap()
            .hash(),
        before.hash()
    );
    let mut edited = world;
    edited.domains[0]
        .xml_inactive
        .extend_from_slice(b"<!-- edited -->");
    harness.change_world(edited);
    let after = harness
        .hypervisor()
        .domain_xml(uuid, XmlKind::Inactive)
        .unwrap();
    assert_ne!(after.hash(), before.hash());
}

pub fn xml_refuses_the_oversized_and_the_malformed<H: Harness>() {
    let mut world = World::sample(4);
    world.domains[0].xml_inactive = vec![b'a'; MAX_XML_BYTES];
    world.domains[1].xml_inactive = vec![b'a'; MAX_XML_BYTES + 1];
    // A D-Bus string cannot hold a NUL or bad UTF-8 (the bus refuses the message), so only a
    // transport that carries bytes is asked for those two.
    world.domains[2].xml_inactive = b"<domain>\0</domain>".to_vec();
    world.domains[3].xml_inactive = vec![0xff, 0xfe, b'<'];
    let harness: H = start(world.clone());
    let ask = |i: usize| {
        harness
            .hypervisor()
            .domain_xml(uuid_of(&world.domains[i]), XmlKind::Inactive)
    };
    assert_eq!(ask(0).unwrap().as_bytes().len(), MAX_XML_BYTES);
    assert!(matches!(
        expect_err(ask(1)),
        HvError::TooLarge {
            limit: MAX_XML_BYTES,
            ..
        }
    ));
    if H::CARRIES_RAW_BYTES {
        assert!(matches!(expect_err(ask(2)), HvError::Malformed(_)));
        assert!(matches!(expect_err(ask(3)), HvError::Malformed(_)));
    }
}

//! The contract suite of `sysdeck-libvirt`, against libvirt-dbus's interface served by a fake on a
//! private bus, and what only this transport can be asked.

mod support;

use support::DbusHarness;
use sysdeck_libvirt::contract::Harness;
use sysdeck_libvirt::limits::MAX_DOMAINS;
use sysdeck_libvirt::{HvError, Hypervisor, World, WorldDomain};
use sysdeck_machine_spec::Connection;

sysdeck_libvirt::hypervisor_contract!(DbusHarness);

#[test]
fn it_is_the_session_connection_and_has_no_console() {
    let harness = DbusHarness::start(Connection::Session, World::sample(1));
    let hv = harness.hypervisor();
    assert_eq!(hv.connection(), Connection::Session);
    assert!(!hv.capabilities().console);
}

#[test]
fn a_list_over_the_bound_is_refused_before_any_domain_is_asked_about() {
    let world = World {
        domains: (0..=MAX_DOMAINS).map(WorldDomain::sample).collect(),
    };
    let harness = DbusHarness::start(Connection::Session, world);
    assert!(matches!(
        harness.hypervisor().list_domains(),
        Err(HvError::TooMany { .. })
    ));
    assert_eq!(harness.domains_read(), 0);
}

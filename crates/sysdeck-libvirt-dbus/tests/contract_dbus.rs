//! The contract suite of `sysdeck-libvirt`, against libvirt-dbus's interface served by a fake on a
//! private bus, and what only this transport can be asked.

mod support;

use support::DbusHarness;
use sysdeck_libvirt::contract::Harness;
use sysdeck_libvirt::limits::MAX_DOMAINS;
use sysdeck_libvirt::{HvError, Hypervisor, Unavailable, World, WorldDomain};
use sysdeck_libvirt_dbus::DbusHypervisor;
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
fn the_connection_is_made_by_the_first_call() {
    let harness = DbusHarness::start(Connection::Session, World::sample(2));
    let hv = DbusHypervisor::at(&harness.address());
    assert_eq!(hv.list_domains().unwrap().len(), 2);
    assert_eq!(hv.list_domains().unwrap().len(), 2);
}

#[test]
fn a_bus_that_is_not_there_is_not_running() {
    let hv = DbusHypervisor::at("unix:path=/nonexistent/sysdeck-test-bus");
    assert_eq!(
        hv.list_domains(),
        Err(HvError::Unavailable(Unavailable::NotRunning))
    );
    let hv = DbusHypervisor::at("this is not an address");
    assert_eq!(
        hv.list_domains(),
        Err(HvError::Unavailable(Unavailable::NotRunning))
    );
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

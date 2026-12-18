//! The cases about one domain and about changing it: the pin, the checks right before acting,
//! and that a refused request is never seen by the backend.

use super::{Harness, expect_err, uuid_of};
use crate::action::Action;
use crate::error::{HvError, Stale};
use crate::hypervisor::{Call, Hypervisor};
use crate::pin::{Pin, act};
use crate::state::DomainState;
use crate::world::{World, WorldDomain};
use crate::xml::XmlKind;
use sysdeck_machine_spec::Connection;

fn one(state: i32) -> World {
    let mut world = World::sample(2);
    world.domains[0].raw.state = state;
    world
}

fn target() -> crate::uuid::DomainUuid {
    uuid_of(&WorldDomain::sample(0))
}

fn start<H: Harness>(state: i32) -> H {
    H::start(Connection::Session, one(state))
}

fn pin_of(hv: &impl Hypervisor, with_xml: bool) -> Pin {
    let info = hv.domain(target()).unwrap();
    let xml = with_xml.then(|| hv.domain_xml(target(), XmlKind::Inactive).unwrap().hash());
    Pin::new(target(), info.state(), xml)
}

fn state_of(hv: &impl Hypervisor) -> DomainState {
    hv.domain(target()).unwrap().state()
}

fn changes<H: Harness>(harness: &H) -> Vec<Call> {
    harness.calls().into_iter().filter(Call::changes).collect()
}

pub fn domain_gives_one_machine<H: Harness>() {
    let mut world = World::sample(3);
    world.domains[1].raw.state = 1;
    world.domains[1].raw.autostart = true;
    let harness = H::start(Connection::Session, world.clone());
    let info = harness
        .hypervisor()
        .domain(uuid_of(&world.domains[1]))
        .unwrap();
    assert_eq!(info.name().as_str(), "vm1");
    assert_eq!(info.state(), DomainState::Running);
    assert!(info.autostart());
    assert_eq!(info.uuid(), uuid_of(&world.domains[1]));
    let stranger = uuid_of(&WorldDomain::sample(9));
    assert_eq!(
        expect_err(harness.hypervisor().domain(stranger)),
        HvError::NotFound
    );
}

pub fn domain_refuses_a_bad_reply<H: Harness>() {
    let mut world = World::sample(1);
    world.domains[0].raw.state = 99;
    let harness = H::start(Connection::Session, world);
    assert!(matches!(
        expect_err(harness.hypervisor().domain(target())),
        HvError::Malformed(_)
    ));
}

pub fn a_machine_goes_through_its_life<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    for (action, then) in [
        (Action::Start, DomainState::Running),
        (Action::Suspend, DomainState::Paused),
        (Action::Resume, DomainState::Running),
        (Action::Reboot, DomainState::Running),
        (Action::Shutdown, DomainState::ShutOff),
        (Action::Start, DomainState::Running),
        (Action::ForceOff, DomainState::ShutOff),
    ] {
        act(hv, &pin_of(hv, true), action).unwrap();
        assert_eq!(state_of(hv), then, "after {action:?}");
    }
    let acts: Vec<_> = changes(&harness);
    assert_eq!(acts.len(), 7);
    assert_eq!(acts[0], Call::Act(target(), Action::Start));
    assert_eq!(acts[6], Call::Act(target(), Action::ForceOff));
}

pub fn autostart_is_switched_on_and_off<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    act(hv, &pin_of(hv, true), Action::Autostart(true)).unwrap();
    assert!(hv.domain(target()).unwrap().autostart());
    act(hv, &pin_of(hv, true), Action::Autostart(false)).unwrap();
    assert!(!hv.domain(target()).unwrap().autostart());
    assert_eq!(state_of(hv), DomainState::ShutOff);
}

pub fn an_action_only_touches_its_machine<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    act(hv, &pin_of(hv, false), Action::Start).unwrap();
    let other = uuid_of(&WorldDomain::sample(1));
    assert_eq!(hv.domain(other).unwrap().state(), DomainState::ShutOff);
    assert_eq!(changes(&harness), [Call::Act(target(), Action::Start)]);
}

pub fn a_refused_action_never_reaches_the_backend<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    let pin = pin_of(hv, true);
    let before = harness.calls().len();
    // Not valid in the state the user saw: refused before anything is read.
    assert_eq!(
        expect_err(act(hv, &pin, Action::Shutdown)),
        HvError::Stale(Stale::NotAllowed)
    );
    assert_eq!(harness.calls().len(), before);
    assert!(changes(&harness).is_empty());
}

pub fn an_action_on_a_machine_in_another_state_is_refused<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    let pin = pin_of(hv, true);
    harness.change_world(one(1));
    assert_eq!(
        expect_err(act(hv, &pin, Action::Start)),
        HvError::Stale(Stale::State)
    );
    assert!(changes(&harness).is_empty());
    assert_eq!(state_of(hv), DomainState::Running);
}

pub fn an_action_on_a_machine_that_was_edited_is_refused<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    let pin = pin_of(hv, true);
    let mut edited = one(5);
    edited.domains[0]
        .xml_inactive
        .extend_from_slice(b"<!-- edited -->");
    harness.change_world(edited);
    assert_eq!(
        expect_err(act(hv, &pin, Action::Start)),
        HvError::Stale(Stale::Xml)
    );
    assert!(changes(&harness).is_empty());
    assert_eq!(state_of(hv), DomainState::ShutOff);
}

pub fn without_a_seen_definition_an_edit_does_not_stop_the_action<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    let pin = pin_of(hv, false);
    let mut edited = one(5);
    edited.domains[0]
        .xml_inactive
        .extend_from_slice(b"<!-- edited -->");
    harness.change_world(edited);
    act(hv, &pin, Action::Start).unwrap();
    assert_eq!(state_of(hv), DomainState::Running);
}

pub fn an_action_on_an_undefined_machine_is_not_found<H: Harness>() {
    let harness: H = start(5);
    let hv = harness.hypervisor();
    let pin = pin_of(hv, true);
    harness.change_world(World {
        domains: vec![WorldDomain::sample(1)],
    });
    assert_eq!(expect_err(act(hv, &pin, Action::Start)), HvError::NotFound);
    assert!(changes(&harness).is_empty());
}

pub fn an_action_on_an_absent_libvirt_is_unavailable<H: Harness>() {
    let harness = H::absent(Connection::Session);
    let pin = Pin::new(target(), DomainState::ShutOff, None);
    assert!(matches!(
        expect_err(act(harness.hypervisor(), &pin, Action::Start)),
        HvError::Unavailable(_)
    ));
    assert!(harness.calls().is_empty());
}

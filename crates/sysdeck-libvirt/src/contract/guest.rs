//! The cases about freezing a guest through its agent. A transport that cannot must say
//! `Unsupported` and reach nothing; one that can must freeze, thaw and refuse the same way.

use super::{Harness, expect_err, uuid_of};
use crate::error::{GuestFault, HvError, Unavailable};
use crate::hypervisor::{Call, Hypervisor};
use crate::world::{World, WorldDomain};
use sysdeck_machine_spec::Connection;

/// Two machines, the first of them running.
fn running() -> World {
    let mut world = World::sample(2);
    world.domains[0].raw.state = 1;
    world
}

fn target() -> crate::uuid::DomainUuid {
    uuid_of(&WorldDomain::sample(0))
}

fn other() -> crate::uuid::DomainUuid {
    uuid_of(&WorldDomain::sample(1))
}

fn changes<H: Harness>(harness: &H) -> Vec<Call> {
    harness.calls().into_iter().filter(Call::changes).collect()
}

pub fn guest_freeze_is_a_capability_of_the_transport<H: Harness>() {
    let harness = H::start(Connection::System, running());
    let hv = harness.hypervisor();
    assert_eq!(hv.capabilities().guest_freeze, H::GUEST_FREEZE);
    if !H::GUEST_FREEZE {
        assert_eq!(
            expect_err(hv.freeze_guest(target())),
            HvError::Unsupported("guest_freeze")
        );
        assert_eq!(
            expect_err(hv.thaw_guest(target())),
            HvError::Unsupported("guest_freeze")
        );
        assert!(changes(&harness).is_empty());
    }
}

pub fn a_running_guest_is_frozen_and_thawed<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::start(Connection::System, running());
    let hv = harness.hypervisor();
    assert_eq!(hv.freeze_guest(target()), Ok(1));
    assert_eq!(harness.frozen(), [target()]);
    assert_eq!(hv.thaw_guest(target()), Ok(1));
    assert!(harness.frozen().is_empty());
    assert_eq!(
        changes(&harness),
        [Call::FreezeGuest(target()), Call::ThawGuest(target())]
    );
}

/// Measured against a real libvirtd and `qemu-ga`: the agent disables the freeze while the guest is
/// frozen, so a second one is **an error** (never `0` file systems), and the guest stays frozen.
pub fn freezing_a_frozen_guest_is_refused_and_it_stays_frozen<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::start(Connection::System, running());
    let hv = harness.hypervisor();
    assert_eq!(hv.freeze_guest(target()), Ok(1));
    match expect_err(hv.freeze_guest(target())) {
        HvError::Failed(text) => assert!(text.as_str().contains("has been disabled")),
        other => panic!("a second freeze must fail with libvirt's text, not {other:?}"),
    }
    assert_eq!(harness.frozen(), [target()]);
}

/// The first thaw gives the file systems back, the second one has nothing to do and says `0`.
pub fn one_thaw_thaws_and_the_next_one_finds_nothing<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::start(Connection::System, running());
    let hv = harness.hypervisor();
    hv.freeze_guest(target()).unwrap();
    assert_eq!(hv.thaw_guest(target()), Ok(1));
    assert_eq!(hv.thaw_guest(target()), Ok(0));
    assert!(harness.frozen().is_empty());
}

pub fn thawing_what_is_not_frozen_is_not_an_error<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::start(Connection::System, running());
    assert_eq!(harness.hypervisor().thaw_guest(target()), Ok(0));
    assert!(harness.frozen().is_empty());
}

pub fn a_freeze_only_touches_its_machine<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let mut world = running();
    world.domains[1].raw.state = 1;
    let harness = H::start(Connection::System, world);
    harness.hypervisor().freeze_guest(target()).unwrap();
    assert_eq!(harness.frozen(), [target()]);
    assert_ne!(target(), other());
}

pub fn a_machine_that_is_off_is_not_frozen<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::start(Connection::System, World::sample(2));
    assert_eq!(
        expect_err(harness.hypervisor().freeze_guest(target())),
        HvError::Guest(GuestFault::NotRunning)
    );
    assert!(harness.frozen().is_empty());
}

pub fn a_guest_with_no_agent_is_not_frozen<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let mut world = running();
    world.domains[0].agent = false;
    let harness = H::start(Connection::System, world);
    assert_eq!(
        expect_err(harness.hypervisor().freeze_guest(target())),
        HvError::Guest(GuestFault::AgentUnavailable)
    );
    assert!(harness.frozen().is_empty());
}

/// The agent died while the guest was frozen: the thaw fails, and the guest **is still frozen**, which
/// the error must not hide (whoever froze it has to try again, or tell somebody).
pub fn a_thaw_that_cannot_reach_the_agent_says_so_and_leaves_it_frozen<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let mut world = running();
    world.domains[0].frozen = true;
    world.domains[0].agent = false;
    let harness = H::start(Connection::System, world);
    assert_eq!(
        expect_err(harness.hypervisor().thaw_guest(target())),
        HvError::Guest(GuestFault::AgentUnavailable)
    );
    assert_eq!(harness.frozen(), [target()]);
}

pub fn a_guest_that_went_away_while_frozen_has_nothing_frozen<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let mut world = World::sample(2);
    world.domains[0].frozen = true;
    let harness = H::start(Connection::System, world);
    assert_eq!(
        expect_err(harness.hypervisor().thaw_guest(target())),
        HvError::Guest(GuestFault::NotRunning)
    );
    assert!(harness.frozen().is_empty());
}

pub fn freezing_an_unknown_machine_is_not_found<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::start(Connection::System, World::sample(1));
    let stranger = uuid_of(&WorldDomain::sample(9));
    let hv = harness.hypervisor();
    assert_eq!(expect_err(hv.freeze_guest(stranger)), HvError::NotFound);
    assert_eq!(expect_err(hv.thaw_guest(stranger)), HvError::NotFound);
}

pub fn freezing_on_an_absent_libvirt_is_unavailable<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let harness = H::absent(Connection::System);
    let hv = harness.hypervisor();
    assert!(matches!(
        expect_err(hv.freeze_guest(target())),
        HvError::Unavailable(_)
    ));
    assert!(matches!(
        expect_err(hv.thaw_guest(target())),
        HvError::Unavailable(Unavailable::NotInstalled | Unavailable::NotRunning)
    ));
    assert!(changes(&harness).is_empty());
}

/// Libvirt asks for `RUNNING` and nothing else: a paused guest does not run its agent.
pub fn a_paused_guest_is_not_frozen<H: Harness>() {
    if !H::GUEST_FREEZE {
        return;
    }
    let mut world = running();
    world.domains[0].raw.state = 3;
    let harness = H::start(Connection::System, world);
    assert_eq!(
        expect_err(harness.hypervisor().freeze_guest(target())),
        HvError::Guest(GuestFault::NotRunning)
    );
    assert!(harness.frozen().is_empty());
}

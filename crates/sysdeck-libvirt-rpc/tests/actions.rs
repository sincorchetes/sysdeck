//! What only this transport can be asked about the changes: what goes on the wire, what polkit
//! refuses, and the daemon that answers about another domain.

mod support;

use std::time::Duration;

use support::{
    answer, daemon,
    fake::{Fake, reference},
    handshake, mine,
};
use sysdeck_libvirt::{
    Action, Call, DomainState, DomainUuid, FakeHypervisor, HvError, Hypervisor, Pin, World,
    WorldDomain, verify,
};
use sysdeck_libvirt_rpc::{DomainRef, Packet, RpcHypervisor, protocol::write, xdr::Writer};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

const BUDGET: Duration = Duration::from_secs(5);

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
}

fn running_world() -> World {
    let mut world = World::sample(2);
    world.domains[0].raw.state = 1;
    world
}

/// A verified action for the first machine, made against an in-memory copy of the world, so that
/// the real client is asked to apply it and nothing else.
fn verified(action: Action, state: DomainState, world: World) -> sysdeck_libvirt::Verified {
    let local = FakeHypervisor::new(Connection::System, world);
    verify(&local, &Pin::new(uuid(0), state, None), action).unwrap()
}

fn domain_ref() -> DomainRef {
    reference(&WorldDomain::sample(0))
}

#[test]
fn each_action_is_the_procedure_and_the_payload_it_should_be() {
    let with_flags = |reference: &DomainRef| {
        let mut args = Writer::new();
        reference.write(&mut args).unwrap();
        args.u32(0);
        args.into_bytes()
    };
    let bare = |reference: &DomainRef| {
        let mut args = Writer::new();
        reference.write(&mut args).unwrap();
        args.into_bytes()
    };
    let mut on = bare(&domain_ref());
    on.extend_from_slice(&[0, 0, 0, 1]);
    let cases: Vec<(Action, DomainState, i32, Vec<u8>)> = vec![
        (
            Action::Start,
            DomainState::ShutOff,
            write::DOMAIN_CREATE_WITH_FLAGS,
            with_flags(&domain_ref()),
        ),
        (
            Action::Shutdown,
            DomainState::Running,
            write::DOMAIN_SHUTDOWN_FLAGS,
            with_flags(&domain_ref()),
        ),
        (
            Action::ForceOff,
            DomainState::Running,
            write::DOMAIN_DESTROY_FLAGS,
            with_flags(&domain_ref()),
        ),
        (
            Action::Reboot,
            DomainState::Running,
            write::DOMAIN_REBOOT,
            with_flags(&domain_ref()),
        ),
        (
            Action::Suspend,
            DomainState::Running,
            write::DOMAIN_SUSPEND,
            bare(&domain_ref()),
        ),
        (
            Action::Resume,
            DomainState::Paused,
            write::DOMAIN_RESUME,
            bare(&domain_ref()),
        ),
        (
            Action::Autostart(true),
            DomainState::ShutOff,
            write::DOMAIN_SET_AUTOSTART,
            on,
        ),
    ];
    for (action, state, procedure, payload) in cases {
        let mut world = World::sample(1);
        world.domains[0].raw.state = if state == DomainState::ShutOff {
            5
        } else {
            state_code(state)
        };
        let ok = verified(action, state, world);
        let dir = TempDir::new("rpc-wire");
        let (path, daemon) = daemon(&dir, move |mut stream| {
            handshake(&mut stream);
            let lookup = Packet::read(&mut stream).unwrap();
            let mut out = Writer::new();
            domain_ref().write(&mut out).unwrap();
            answer(&mut stream, &lookup, &out.into_bytes());
            let call = Packet::read(&mut stream).unwrap();
            assert_eq!(call.header.procedure, procedure, "{action:?}");
            assert_eq!(call.payload, payload, "{action:?}");
            let mut reply = Writer::new();
            if procedure == write::DOMAIN_CREATE_WITH_FLAGS {
                domain_ref().write(&mut reply).unwrap();
            }
            answer(&mut stream, &call, &reply.into_bytes());
        });
        let hv = RpcHypervisor::at(&path, mine(&dir), Connection::System, BUDGET);
        let applied = hv.apply(&ok);
        // The connection is closed before the daemon is waited for: a daemon that never got
        // its call must fail the test, not wait for one.
        drop(hv);
        daemon.join().unwrap();
        assert_eq!(applied, Ok(()), "{action:?}");
    }
}

fn state_code(state: DomainState) -> i32 {
    match state {
        DomainState::Running => 1,
        DomainState::Paused => 3,
        _ => 5,
    }
}

#[test]
fn a_refusal_of_polkit_is_denied_and_changes_nothing() {
    for code in [88, 45] {
        let fake = Fake::start(running_world());
        *fake.shared.deny.lock().unwrap() = Some(code);
        let hv = RpcHypervisor::at(&fake.path, fake.owner(), Connection::System, BUDGET);
        let pin = Pin::new(uuid(0), DomainState::Running, None);
        assert_eq!(
            sysdeck_libvirt::act(&hv, &pin, Action::ForceOff),
            Err(HvError::Denied)
        );
        let acts = fake.calls().into_iter().filter(Call::changes).count();
        assert_eq!(acts, 0);
        assert_eq!(hv.domain(uuid(0)).unwrap().state(), DomainState::Running);
        assert_eq!(
            *fake.shared.connections.lock().unwrap(),
            1,
            "the connection goes on"
        );
    }
}

#[test]
fn a_machine_that_stopped_after_it_was_verified_is_a_failure_and_not_a_change() {
    let fake = Fake::start(World::sample(2));
    let hv = RpcHypervisor::at(&fake.path, fake.owner(), Connection::System, BUDGET);
    let ok = verified(Action::ForceOff, DomainState::Running, running_world());
    assert!(matches!(hv.apply(&ok), Err(HvError::Failed(_))));
    assert_eq!(hv.domain(uuid(0)).unwrap().state(), DomainState::ShutOff);
}

#[test]
fn an_answer_about_another_domain_is_never_acted_on() {
    let ok = verified(Action::Start, DomainState::ShutOff, World::sample(2));
    let dir = TempDir::new("rpc-other-domain");
    let (path, daemon) = daemon(&dir, |mut stream| {
        handshake(&mut stream);
        let lookup = Packet::read(&mut stream).unwrap();
        let mut out = Writer::new();
        reference(&WorldDomain::sample(1)).write(&mut out).unwrap();
        answer(&mut stream, &lookup, &out.into_bytes());
        assert!(Packet::read(&mut stream).is_err(), "no action must follow");
    });
    let hv = RpcHypervisor::at(&path, mine(&dir), Connection::System, BUDGET);
    assert!(matches!(hv.apply(&ok), Err(HvError::Malformed(_))));
    drop(hv);
    daemon.join().unwrap();
}

#[test]
fn an_action_after_a_hang_up_connects_again_and_acts_once() {
    let fake = Fake::start(World::sample(1));
    let hv = RpcHypervisor::at(&fake.path, fake.owner(), Connection::System, BUDGET);
    hv.list_domains().unwrap();
    fake.shared
        .hang_up
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let pin = Pin::new(uuid(0), DomainState::ShutOff, None);
    assert!(sysdeck_libvirt::act(&hv, &pin, Action::Start).is_err());
    let acts = |fake: &Fake| fake.calls().into_iter().filter(Call::changes).count();
    assert_eq!(
        acts(&fake),
        0,
        "an action that did not arrive is not repeated by itself"
    );
    sysdeck_libvirt::act(&hv, &pin, Action::Start).unwrap();
    assert_eq!(acts(&fake), 1);
}

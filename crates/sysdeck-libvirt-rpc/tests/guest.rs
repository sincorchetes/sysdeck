//! The freeze of a guest through the client: what the daemon says in each failure, what a daemon
//! that lies can make of it, and that a refusal freezes nothing.

mod support;

use std::os::unix::net::UnixStream;
use std::time::Duration;

use support::{answer, daemon, fake::Fake, handshake, mine};
use sysdeck_libvirt::{Call, DomainUuid, GuestFault, HvError, Hypervisor, World, WorldDomain};
use sysdeck_libvirt_rpc::{
    DomainRef, Packet, RpcHypervisor,
    protocol::{error_code, guest},
    xdr::Writer,
};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

fn target() -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(0).raw.uuid).unwrap()
}

fn running() -> World {
    let mut world = World::sample(1);
    world.domains[0].raw.state = 1;
    world
}

fn against(fake: &Fake) -> RpcHypervisor {
    RpcHypervisor::at(
        &fake.path,
        fake.owner(),
        Connection::System,
        Duration::from_secs(5),
    )
}

#[test]
fn what_the_agent_says_is_told_apart_by_its_code() {
    let fake = Fake::start(running());
    let hv = against(&fake);
    for (code, wanted) in [
        (
            error_code::AGENT_UNRESPONSIVE,
            HvError::Guest(GuestFault::AgentUnavailable),
        ),
        (
            error_code::ARGUMENT_UNSUPPORTED,
            HvError::Guest(GuestFault::AgentUnavailable),
        ),
        (
            error_code::OPERATION_INVALID,
            HvError::Guest(GuestFault::NotRunning),
        ),
        (error_code::AGENT_COMMAND_TIMEOUT, HvError::TimedOut),
        (error_code::OPERATION_TIMEOUT, HvError::TimedOut),
    ] {
        *fake.shared.guest_error.lock().unwrap() = Some(code);
        assert_eq!(hv.freeze_guest(target()), Err(wanted.clone()), "{code}");
        assert_eq!(hv.thaw_guest(target()), Err(wanted), "{code}");
    }
}

#[test]
fn a_timeout_reaches_the_daemon_so_the_caller_knows_it_may_be_frozen() {
    let fake = Fake::start(running());
    *fake.shared.guest_error.lock().unwrap() = Some(error_code::AGENT_COMMAND_TIMEOUT);
    let hv = against(&fake);
    assert_eq!(hv.freeze_guest(target()), Err(HvError::TimedOut));
    assert_eq!(fake.calls(), [Call::FreezeGuest(target())]);
}

#[test]
fn polkit_saying_no_freezes_nothing() {
    let fake = Fake::start(running());
    *fake.shared.deny.lock().unwrap() = Some(error_code::ACCESS_DENIED);
    let hv = against(&fake);
    assert_eq!(hv.freeze_guest(target()), Err(HvError::Denied));
    assert!(!fake.shared.world.lock().unwrap().domains[0].frozen);
    assert!(fake.calls().is_empty());
}

#[test]
fn the_client_sends_no_mount_points_and_no_flags_for_the_thaw_either() {
    // The fake refuses both, like the daemon: a thaw that works proves what was sent.
    let fake = Fake::start(running());
    let hv = against(&fake);
    assert_eq!(hv.freeze_guest(target()), Ok(1));
    assert_eq!(hv.thaw_guest(target()), Ok(1));
}

/// The client against a daemon that answers the freeze with `reply`, and what it made of it.
fn freeze_answered_with(reply: Vec<u8>) -> Result<u32, HvError> {
    let dir = TempDir::new("rpc-guest");
    let (path, daemon) = daemon(&dir, move |mut stream: UnixStream| {
        handshake(&mut stream);
        let lookup = Packet::read(&mut stream).unwrap();
        let mut out = Writer::new();
        DomainRef {
            name: "vm0".into(),
            uuid: target().to_bytes(),
            id: 7,
        }
        .write(&mut out)
        .unwrap();
        answer(&mut stream, &lookup, &out.into_bytes());
        let freeze = Packet::read(&mut stream).unwrap();
        assert_eq!(freeze.header.procedure, guest::DOMAIN_FSFREEZE);
        answer(&mut stream, &freeze, &reply);
    });
    let result = RpcHypervisor::at(
        &path,
        mine(&dir),
        Connection::System,
        Duration::from_secs(5),
    )
    .freeze_guest(target());
    daemon.join().unwrap();
    result
}

fn int(value: i32) -> Vec<u8> {
    let mut out = Writer::new();
    out.i32(value);
    out.into_bytes()
}

#[test]
fn a_count_of_file_systems_is_what_the_daemon_says() {
    assert_eq!(freeze_answered_with(int(3)), Ok(3));
    assert_eq!(freeze_answered_with(int(0)), Ok(0));
}

#[test]
fn a_negative_count_is_malformed_and_not_taken_for_a_number() {
    for bad in [-1, i32::MIN] {
        assert!(
            matches!(freeze_answered_with(int(bad)), Err(HvError::Malformed(_))),
            "{bad}"
        );
    }
}

#[test]
fn bytes_after_the_count_or_a_count_cut_short_are_malformed() {
    let mut trailing = int(1);
    trailing.extend_from_slice(&[0, 0, 0, 0]);
    assert!(matches!(
        freeze_answered_with(trailing),
        Err(HvError::Malformed(_))
    ));
    for short in [Vec::new(), vec![0, 0]] {
        assert!(matches!(
            freeze_answered_with(short),
            Err(HvError::Malformed(_))
        ));
    }
}

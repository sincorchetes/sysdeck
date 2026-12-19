//! What only this transport can be asked: the daemon refusing, lying or hanging up, and the
//! connection that is made again.

mod support;

use std::{os::unix::fs::PermissionsExt, time::Duration};

use support::{
    answer, daemon,
    fake::Fake,
    handshake, mine, refuse,
    stats::{Typed, put},
};
use sysdeck_libvirt::{
    Call, DomainUuid, HvError, Hypervisor, Unavailable, World, WorldDomain, XmlKind,
};
use sysdeck_libvirt_rpc::{
    DomainRef, Header, Kind, Packet, RpcHypervisor, Status, protocol::PROGRAM, xdr::Writer,
};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

const BUDGET: Duration = Duration::from_secs(5);

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
}

fn client(path: &std::path::Path, owner: u32) -> RpcHypervisor {
    RpcHypervisor::at(path, owner, Connection::System, BUDGET)
}

fn reference(index: usize) -> DomainRef {
    DomainRef {
        name: format!("vm{index}"),
        uuid: uuid(index).to_bytes(),
        id: -1,
    }
}

/// A reply to the bulk stats with one record of `params`.
fn stats_record(who: &DomainRef, params: &[(&str, Typed)]) -> Vec<u8> {
    let mut out = Writer::new();
    out.u32(1);
    who.write(&mut out).unwrap();
    out.u32(params.len() as u32);
    for (name, value) in params {
        put(&mut out, name, value.clone());
    }
    out.into_bytes()
}

#[test]
fn the_connection_is_made_again_after_the_daemon_hangs_up() {
    let fake = Fake::start(World::sample(2));
    let hv = client(&fake.path, fake.owner());
    assert_eq!(hv.list_domains().unwrap().len(), 2);
    fake.shared
        .hang_up
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        hv.list_domains(),
        Err(HvError::Unavailable(Unavailable::NotRunning))
    );
    assert_eq!(hv.list_domains().unwrap().len(), 2);
    assert_eq!(*fake.shared.connections.lock().unwrap(), 2);
}

#[test]
fn a_connection_that_works_is_kept() {
    let fake = Fake::start(World::sample(1));
    let hv = client(&fake.path, fake.owner());
    for _ in 0..3 {
        hv.list_domains().unwrap();
    }
    assert_eq!(*fake.shared.connections.lock().unwrap(), 1);
}

#[test]
fn a_refusal_does_not_break_the_connection() {
    let fake = Fake::start(World::sample(1));
    let hv = client(&fake.path, fake.owner());
    let stranger = uuid(9);
    assert_eq!(
        hv.domain_xml(stranger, XmlKind::Live).unwrap_err(),
        HvError::NotFound
    );
    assert!(hv.domain_xml(uuid(0), XmlKind::Live).is_ok());
    assert_eq!(*fake.shared.connections.lock().unwrap(), 1);
}

#[test]
fn a_socket_of_another_user_is_not_used() {
    let fake = Fake::start(World::sample(1));
    let hv = client(&fake.path, fake.owner() + 1);
    assert!(matches!(hv.list_domains(), Err(HvError::Failed(_))));
    assert_eq!(fake.calls(), Vec::<Call>::new());
}

#[test]
fn a_socket_nobody_may_open_is_a_refusal() {
    let dir = TempDir::new("rpc-closed");
    let (path, daemon) = daemon(&dir, |_| {});
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
    let result = client(&path, mine(&dir)).list_domains();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result, Err(HvError::Denied));
    drop(daemon);
}

#[test]
fn each_connection_asks_the_daemon_for_its_own_uri() {
    for (which, uri) in [
        (Connection::System, "qemu:///system"),
        (Connection::Session, "qemu:///session"),
    ] {
        let dir = TempDir::new("rpc-uri");
        let (path, daemon) = daemon(&dir, move |mut stream| {
            let list = Packet::read(&mut stream).unwrap();
            answer(&mut stream, &list, &[0, 0, 0, 1, 0, 0, 0, 0]);
            let open = Packet::read(&mut stream).unwrap();
            let mut expected = Writer::new();
            expected.u32(1).string("uri", uri, 64).unwrap().u32(0);
            assert_eq!(open.payload, expected.into_bytes());
            answer(&mut stream, &open, &[]);
        });
        let hv = RpcHypervisor::at(&path, mine(&dir), which, BUDGET);
        let _ = hv.list_domains();
        daemon.join().unwrap();
    }
}

#[test]
fn what_the_daemon_refuses_is_told_in_the_terms_of_the_contract() {
    let cases = [
        (88, HvError::Denied),
        (45, HvError::Denied),
        (42, HvError::NotFound),
    ];
    for (code, expected) in cases {
        let dir = TempDir::new("rpc-refuse");
        let (path, daemon) = daemon(&dir, move |mut stream| {
            handshake(&mut stream);
            let call = Packet::read(&mut stream).unwrap();
            refuse(&mut stream, &call, code, "no");
        });
        let result = client(&path, mine(&dir)).domain_xml(uuid(0), XmlKind::Live);
        assert_eq!(result.unwrap_err(), expected, "{code}");
        daemon.join().unwrap();
    }
}

/// Runs `script` as the daemon after the handshake and returns what the client made of the
/// first list it asked for.
fn list_against(
    script: impl FnOnce(&mut std::os::unix::net::UnixStream, Packet) + Send + 'static,
) -> HvError {
    let dir = TempDir::new("rpc-hostile");
    let (path, daemon) = daemon(&dir, move |mut stream| {
        handshake(&mut stream);
        let call = Packet::read(&mut stream).unwrap();
        script(&mut stream, call);
    });
    let error = client(&path, mine(&dir)).list_domains().unwrap_err();
    daemon.join().unwrap();
    error
}

#[test]
fn a_reply_with_more_than_the_bound_of_parameters_is_refused() {
    let error = list_against(|stream, call| {
        let mut out = Writer::new();
        out.u32(1);
        reference(0).write(&mut out).unwrap();
        out.u32(4097);
        answer(stream, &call, &out.into_bytes());
    });
    assert_eq!(
        error,
        HvError::TooMany {
            what: "parameters",
            limit: 4096
        }
    );
}

#[test]
fn a_parameter_of_an_unknown_type_or_of_the_wrong_one_is_malformed() {
    let error = list_against(|stream, call| {
        let mut out = Writer::new();
        out.u32(1);
        reference(0).write(&mut out).unwrap();
        out.u32(1)
            .string("f", "state.state", 64)
            .unwrap()
            .i32(9)
            .u32(0);
        answer(stream, &call, &out.into_bytes());
    });
    assert!(matches!(error, HvError::Malformed(_)));
    let error = list_against(|stream, call| {
        let params = [
            ("state.state", Typed::UInt(1)),
            ("vcpu.maximum", Typed::UInt(1)),
            ("balloon.maximum", Typed::ULLong(1)),
        ];
        answer(stream, &call, &stats_record(&reference(0), &params));
        // The two lists of the flags come before the domains are put together.
        for _ in 0..2 {
            let list = Packet::read(stream).unwrap();
            answer(stream, &list, &[0; 8]);
        }
    });
    assert!(
        matches!(error, HvError::Malformed(_)),
        "a state of the wrong type"
    );
}

#[test]
fn a_reply_with_something_left_over_is_malformed() {
    let error = list_against(|stream, call| {
        let mut bytes = stats_record(&reference(0), &[]);
        bytes.extend_from_slice(&[0; 4]);
        answer(stream, &call, &bytes);
    });
    assert!(matches!(error, HvError::Malformed(_)));
}

#[test]
fn an_event_in_place_of_the_reply_is_malformed_and_ends_the_connection() {
    let error = list_against(|stream, call| {
        let header = Header {
            program: PROGRAM,
            version: 1,
            procedure: call.header.procedure,
            kind: Kind::Event,
            serial: call.header.serial,
            status: Status::Ok,
        };
        Packet::new(header, vec![]).write(stream).unwrap();
    });
    assert!(matches!(error, HvError::Malformed(_)));
}

#[test]
fn the_stats_of_another_domain_are_not_taken_for_the_one_asked() {
    let dir = TempDir::new("rpc-other");
    let (path, daemon) = daemon(&dir, |mut stream| {
        handshake(&mut stream);
        let lookup = Packet::read(&mut stream).unwrap();
        let mut out = Writer::new();
        reference(0).write(&mut out).unwrap();
        answer(&mut stream, &lookup, &out.into_bytes());
        let stats = Packet::read(&mut stream).unwrap();
        let params = [
            ("state.state", Typed::Int(1)),
            ("vcpu.maximum", Typed::UInt(1)),
            ("balloon.maximum", Typed::ULLong(1)),
        ];
        answer(&mut stream, &stats, &stats_record(&reference(1), &params));
    });
    let result = client(&path, mine(&dir)).domain(uuid(0));
    assert!(matches!(result, Err(HvError::Malformed(_))));
    daemon.join().unwrap();
}

#[test]
fn the_system_connection_offers_stats_in_bulk_and_no_console_yet() {
    let hv = RpcHypervisor::system();
    assert_eq!(hv.connection(), Connection::System);
    let capabilities = hv.capabilities();
    assert!(capabilities.bulk_stats);
    assert!(!capabilities.console);
}

#[test]
fn the_two_flags_of_a_domain_are_each_what_the_daemon_says() {
    let mut world = World::sample(4);
    for (index, (autostart, persistent)) in
        [(false, false), (false, true), (true, false), (true, true)]
            .into_iter()
            .enumerate()
    {
        world.domains[index].raw.autostart = autostart;
        world.domains[index].raw.persistent = persistent;
    }
    let fake = Fake::start(world);
    let hv = client(&fake.path, fake.owner());
    for (index, expected) in [(false, false), (false, true), (true, false), (true, true)]
        .into_iter()
        .enumerate()
    {
        let one = hv.domain(uuid(index)).unwrap();
        assert_eq!(
            (one.autostart(), one.persistent()),
            expected,
            "domain {index}"
        );
    }
    let list = hv.list_domains().unwrap();
    for (index, expected) in [(false, false), (false, true), (true, false), (true, true)]
        .into_iter()
        .enumerate()
    {
        let listed = list.iter().find(|d| d.uuid() == uuid(index)).unwrap();
        assert_eq!(
            (listed.autostart(), listed.persistent()),
            expected,
            "listed {index}"
        );
    }
}

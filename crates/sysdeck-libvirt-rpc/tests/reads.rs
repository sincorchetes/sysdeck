//! What only this transport can be asked: the daemon refusing, lying or hanging up, and the
//! connection that is made again.

mod support;

use std::{os::unix::fs::PermissionsExt, time::Duration};

use support::{answer, daemon, fake::Fake, handshake, mine, refuse};
use sysdeck_libvirt::{
    Call, DomainUuid, HvError, Hypervisor, Unavailable, World, WorldDomain, XmlKind,
};
use sysdeck_libvirt_rpc::{Packet, RpcHypervisor, xdr::Writer};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

const BUDGET: Duration = Duration::from_secs(5);

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
}

fn client(path: &std::path::Path, owner: u32) -> RpcHypervisor {
    RpcHypervisor::at(path, owner, Connection::System, BUDGET)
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

#[test]
fn a_daemon_that_is_slow_is_timed_out_and_not_taken_for_gone() {
    let dir = TempDir::new("rpc-slow");
    let (path, daemon) = daemon(&dir, |mut stream| {
        handshake(&mut stream);
        let _ = Packet::read(&mut stream);
        std::thread::sleep(Duration::from_millis(600));
    });
    let started = std::time::Instant::now();
    let hv = RpcHypervisor::at(
        &path,
        mine(&dir),
        Connection::System,
        Duration::from_millis(200),
    );
    assert_eq!(hv.list_domains(), Err(HvError::TimedOut));
    assert!(started.elapsed() < Duration::from_millis(550));
    drop(hv);
    daemon.join().unwrap();
}

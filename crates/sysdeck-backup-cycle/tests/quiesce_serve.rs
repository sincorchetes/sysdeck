#![allow(clippy::unwrap_used)]

//! The client of the cycle against the real server of the unit, over a real unix socket, with a fake
//! libvirt: what each side does with the other's lines, end to end.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::Path;

use sysdeck_backup_cycle::{Freezer, Froze, SocketFreezer, Stop, Thawed};
use sysdeck_backup_guest::{DiskPin, OnAgentFailure, Wanted, Why};
use sysdeck_backup_guest_run::{Dev, FakeHost, Serving, SocketWire, StateDir, SystemClock, serve};
use sysdeck_backup_snap::{LvmName, RunId, Source, VolumeList};
use sysdeck_libvirt::{DomainUuid, FakeHypervisor, World, sample_uuid};
use sysdeck_machine_spec::Connection;
use sysdeck_machine_xml::guest_disks;
use sysdeck_testutil::TempDir;

const LV: Dev = Dev {
    major: 253,
    minor: 3,
};
const TABLE: &str = "30 22 253:3 / /var/lib/libvirt rw - ext4 /dev/mapper/vg0-vms rw\n";
const DISK: &str =
    "<disk type='file' device='disk'><source file='/var/lib/libvirt/images/m0.qcow2'/></disk>";

fn xml() -> Vec<u8> {
    format!("<domain type='kvm'><name>vm</name><devices>{DISK}</devices></domain>").into_bytes()
}

fn uuid() -> DomainUuid {
    DomainUuid::parse(&sample_uuid(0)).unwrap()
}

struct Rig {
    libvirt: FakeHypervisor,
    host: FakeHost,
    runtime: TempDir,
    state: TempDir,
    socket: TempDir,
}

fn rig(agent: bool) -> Rig {
    let mut world = World::sample(1);
    let domain = &mut world.domains[0];
    domain.raw.state = 1;
    domain.xml_inactive = xml();
    domain.xml_live = xml();
    domain.agent = agent;
    let make = |name| {
        let dir = TempDir::new(name);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    };
    Rig {
        libvirt: FakeHypervisor::new(Connection::System, world),
        host: FakeHost::new()
            .mounts(TABLE)
            .block("/dev/vg0/vms", LV)
            .file("/var/lib/libvirt/images/m0.qcow2", LV),
        runtime: make("quiesce-run"),
        state: make("quiesce-state"),
        socket: make("quiesce-socket"),
    }
}

fn wanted(policy: OnAgentFailure) -> Vec<Wanted> {
    vec![Wanted {
        uuid: uuid(),
        pin: DiskPin::of(&guest_disks(&xml()).unwrap()),
        on_agent_failure: policy,
        accept_inconsistent: false,
    }]
}

fn source() -> Source {
    Source::Lvm {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("vms").unwrap(),
    }
}

/// Serves one connection with the real server, while `client` runs on the other side of the socket.
fn with_unit<T>(rig: &Rig, profile: &[Wanted], client: impl FnOnce(&Path) -> T) -> T {
    let path = rig.socket.path().join("s.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let (runtime, state) = (
        StateDir::open(rig.runtime.path()).unwrap(),
        StateDir::open(rig.state.path()).unwrap(),
    );
    let volumes = VolumeList::parse("vg0/vms /var/lib/libvirt\n").unwrap();
    std::thread::scope(|scope| {
        let server = scope.spawn(|| {
            let (stream, _) = listener.accept().unwrap();
            let with = Serving {
                libvirt: &rig.libvirt,
                host: &rig.host,
                clock: &SystemClock::new(),
                runtime: &runtime,
                state: &state,
                volumes: &volumes,
                profile: Some(profile),
                expected_uid: fs::metadata(rig.runtime.path()).unwrap().uid(),
            };
            serve(&mut SocketWire::new(stream).unwrap(), &with)
        });
        let result = client(&path);
        server.join().unwrap();
        result
    })
}

fn record(rig: &Rig) -> String {
    fs::read_to_string(rig.state.path().join("last")).unwrap()
}

#[test]
fn the_machines_are_frozen_for_the_snapshot_and_thawed_when_the_cycle_says_so() {
    let rig = rig(true);
    with_unit(&rig, &wanted(OnAgentFailure::Abort), |path| {
        let mut freezer = SocketFreezer::new(path);
        let Ok(Froze::Ready { frozen, hold }) = freezer.freeze(RunId::new(7), &source()) else {
            panic!("not ready");
        };
        assert_eq!(frozen, 1);
        assert_eq!(
            rig.libvirt.frozen(),
            [uuid()],
            "frozen while the snapshot is taken"
        );
        assert_eq!(hold.thaw(), Thawed::Thawed);
    });
    assert!(rig.libvirt.frozen().is_empty());
    assert!(record(&rig).contains(" frozen "), "{}", record(&rig));
}

#[test]
fn a_cycle_that_goes_without_thawing_leaves_the_guests_thawed_and_the_copy_unbelieved() {
    let rig = rig(true);
    with_unit(&rig, &wanted(OnAgentFailure::Abort), |path| {
        let mut freezer = SocketFreezer::new(path);
        let Ok(Froze::Ready { hold, .. }) = freezer.freeze(RunId::new(7), &source()) else {
            panic!("not ready");
        };
        drop(hold);
    });
    assert!(rig.libvirt.frozen().is_empty());
    assert!(record(&rig).contains("crash_failed"), "{}", record(&rig));
}

#[test]
fn a_profile_with_no_machine_freezes_nothing() {
    let rig = rig(true);
    let froze = with_unit(&rig, &[], |path| {
        SocketFreezer::new(path).freeze(RunId::new(7), &source())
    });
    assert!(matches!(froze, Ok(Froze::Nothing)));
    assert!(rig.libvirt.frozen().is_empty());
}

#[test]
fn a_machine_without_agent_stops_the_run_by_its_policy_and_names_it() {
    let rig = rig(false);
    let stop = with_unit(&rig, &wanted(OnAgentFailure::Abort), |path| {
        SocketFreezer::new(path).freeze(RunId::new(7), &source())
    });
    assert_eq!(
        stop.err(),
        Some(Stop::Abort(vec![(uuid(), Why::AgentUnavailable)]))
    );
    assert!(rig.libvirt.frozen().is_empty());
}

#[test]
fn a_machine_without_agent_that_may_continue_is_not_the_cycles_business() {
    let rig = rig(false);
    let froze = with_unit(&rig, &wanted(OnAgentFailure::Continue), |path| {
        SocketFreezer::new(path).freeze(RunId::new(7), &source())
    });
    assert!(matches!(froze, Ok(Froze::Nothing)), "{froze:?}");
    assert!(record(&rig).contains("crash_agent_unavailable"));
}

#[test]
fn a_volume_that_root_did_not_list_is_refused_by_the_unit() {
    let rig = rig(true);
    let other = Source::Lvm {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("other").unwrap(),
    };
    let stop = with_unit(&rig, &wanted(OnAgentFailure::Abort), |path| {
        SocketFreezer::new(path).freeze(RunId::new(7), &other)
    });
    assert_eq!(
        stop.err(),
        Some(Stop::Refused(sysdeck_backup_guest::Refusal::Volume))
    );
}

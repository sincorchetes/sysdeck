#![allow(clippy::unwrap_used)]

use sysdeck_backup_guest::{OnAgentFailure, plan};
use sysdeck_backup_snap::{LvmName, Source};
use sysdeck_libvirt::{
    Call, DomainInfo, DomainStats, DomainXml, FakeHypervisor, Unavailable, Verified, World,
    WorldDomain, sample_uuid,
};
use sysdeck_machine_spec::Connection;

use super::*;
use crate::{fake::FakeHost, host::Dev};

const LV: Dev = Dev {
    major: 253,
    minor: 3,
};
const TABLE: &str = "30 22 253:3 / /var/lib/libvirt rw - ext4 /dev/mapper/vg0-vms rw\n";

fn volume() -> VolumeOfRun {
    VolumeOfRun {
        source: Source::Lvm {
            vg: LvmName::new("vg0").unwrap(),
            lv: LvmName::new("vms").unwrap(),
        },
        mount_point: "/var/lib/libvirt".to_owned(),
    }
}

fn host() -> FakeHost {
    FakeHost::new()
        .mounts(TABLE)
        .block("/dev/vg0/vms", LV)
        .file("/var/lib/libvirt/images/a.qcow2", LV)
        .file("/srv/b.qcow2", Dev::new(8, 2))
}

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&sample_uuid(index)).unwrap()
}

fn domain_xml(devices: &str) -> Vec<u8> {
    format!("<domain type='kvm'><name>vm</name><devices>{devices}</devices></domain>").into_bytes()
}

fn file_disk(path: &str) -> String {
    format!("<disk type='file' device='disk'><source file='{path}'/></disk>")
}

const POOL_DISK: &str =
    "<disk type='volume' device='disk'><source pool='default' volume='a.qcow2'/></disk>";

/// A machine that runs, whose configuration says `inactive` and which libvirt shows as `live`.
fn running(index: usize, inactive: &str, live: &str) -> WorldDomain {
    let mut domain = WorldDomain::sample(index);
    domain.raw.state = 1;
    domain.xml_inactive = domain_xml(inactive);
    domain.xml_live = domain_xml(live);
    domain
}

fn libvirt(domains: Vec<WorldDomain>) -> FakeHypervisor {
    FakeHypervisor::new(Connection::System, World { domains })
}

fn wanted(index: usize, pin: DiskPin) -> Wanted {
    Wanted {
        uuid: uuid(index),
        pin,
        on_agent_failure: OnAgentFailure::Continue,
        accept_inconsistent: false,
    }
}

fn disks_of(xml: &[u8]) -> Vec<GuestDisk> {
    guest_disks(xml).unwrap()
}

#[test]
fn the_pin_is_of_the_configured_disks_and_the_places_are_of_the_live_ones() {
    let live = file_disk("/var/lib/libvirt/images/a.qcow2");
    let hv = libvirt(vec![running(0, POOL_DISK, &live)]);
    let seen = gather(&hv, &host(), &volume(), &[wanted(0, DiskPin::of(&[]))]).unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].running);
    assert_eq!(
        seen[0].pin_now,
        DiskPin::of(&disks_of(&domain_xml(POOL_DISK)))
    );
    assert_ne!(seen[0].pin_now, DiskPin::of(&disks_of(&domain_xml(&live))));
    assert_eq!(
        seen[0].disks,
        [Disk {
            placement: Placement::OnRun(volume().source),
            writable: true
        }]
    );
}

#[test]
fn a_machine_that_does_not_run_is_not_looked_into() {
    for state in [5, 3, 0] {
        let mut off = running(0, &file_disk("/srv/b.qcow2"), &file_disk("/srv/b.qcow2"));
        off.raw.state = state;
        let hv = libvirt(vec![off]);
        let seen = gather(&hv, &host(), &volume(), &[wanted(0, DiskPin::of(&[]))]).unwrap();
        assert!(!seen[0].running, "{state}");
        assert!(seen[0].disks.is_empty());
        assert_eq!(hv.calls(), [Call::Domain(uuid(0))], "{state}");
    }
}

#[test]
fn a_machine_that_libvirt_does_not_have_is_left_out_and_the_order_is_the_profiles() {
    let disk = file_disk("/srv/b.qcow2");
    let hv = libvirt(vec![running(0, &disk, &disk), running(2, &disk, &disk)]);
    let profile = [
        wanted(2, DiskPin::of(&[])),
        wanted(1, DiskPin::of(&[])),
        wanted(0, DiskPin::of(&[])),
    ];
    let seen = gather(&hv, &host(), &volume(), &profile).unwrap();
    let who: Vec<DomainUuid> = seen.iter().map(|one| one.uuid).collect();
    assert_eq!(who, [uuid(2), uuid(0)]);
    assert_eq!(gather(&hv, &host(), &volume(), &[]).unwrap(), []);
}

#[test]
fn xml_that_cannot_be_read_as_disks_is_not_what_was_pinned_and_writes_somewhere_unknown() {
    let good = file_disk("/var/lib/libvirt/images/a.qcow2");
    let many = file_disk("/srv/b.qcow2").repeat(65);
    let mut cases = Vec::new();
    for (inactive, live) in [
        (b"<domain".to_vec(), domain_xml(&good)),
        (domain_xml(&good), b"not xml".to_vec()),
        (domain_xml(&many), domain_xml(&good)),
        (domain_xml(&good), domain_xml(&many)),
    ] {
        let mut domain = running(0, "", "");
        domain.xml_inactive = inactive;
        domain.xml_live = live;
        cases.push(domain);
    }
    for domain in cases {
        let hv = libvirt(vec![domain]);
        let pinned = DiskPin::of(&disks_of(&domain_xml(&good)));
        let seen = gather(&hv, &host(), &volume(), &[wanted(0, pinned)]).unwrap();
        assert!(seen[0].running);
        assert_ne!(seen[0].pin_now, pinned);
        assert_eq!(
            seen[0].disks,
            [Disk {
                placement: Placement::Unplaced,
                writable: true
            }]
        );
        // The plan finds it changed, and the policy decides: nothing is frozen on a guess.
        let found = plan(&[wanted(0, pinned)], &seen).unwrap();
        assert!(found.to_freeze().is_empty());
        assert_eq!(found.crash_consistent().len(), 1);
    }
}

#[test]
fn what_is_seen_goes_through_the_plan_to_a_freeze() {
    let disk = file_disk("/var/lib/libvirt/images/a.qcow2");
    let pinned = DiskPin::of(&disks_of(&domain_xml(&disk)));
    let hv = libvirt(vec![running(0, &disk, &disk)]);
    let seen = gather(&hv, &host(), &volume(), &[wanted(0, pinned)]).unwrap();
    assert_eq!(
        plan(&[wanted(0, pinned)], &seen).unwrap().to_freeze(),
        [uuid(0)]
    );
    // The same machine, pinned as another disk, is not the one that was pinned.
    let other = DiskPin::of(&disks_of(&domain_xml(&file_disk("/srv/b.qcow2"))));
    let changed = plan(&[wanted(0, other)], &seen).unwrap();
    assert!(changed.to_freeze().is_empty());
}

#[test]
fn libvirt_that_cannot_say_is_unreachable_and_nothing_is_taken_for_missing() {
    let absent = FakeHypervisor::absent(Connection::System, Unavailable::NotRunning);
    let seen = gather(&absent, &host(), &volume(), &[wanted(0, DiskPin::of(&[]))]);
    assert_eq!(
        seen,
        Err(Unreachable(HvError::Unavailable(Unavailable::NotRunning)))
    );
    for error in [
        HvError::Denied,
        HvError::TimedOut,
        HvError::Malformed("x"),
        HvError::Unavailable(Unavailable::NotInstalled),
    ] {
        let broken = Broken {
            inner: libvirt(vec![running(0, "", "")]),
            domain: Some(error.clone()),
            xml: None,
            only: None,
        };
        assert_eq!(
            gather(&broken, &host(), &volume(), &[wanted(0, DiskPin::of(&[]))]),
            Err(Unreachable(error))
        );
    }
}

#[test]
fn a_failure_on_the_xml_is_unreachable_and_a_machine_that_went_while_looking_is_missing() {
    let disk = file_disk("/srv/b.qcow2");
    for (kind, error) in [
        (XmlKind::Inactive, HvError::TimedOut),
        (XmlKind::Live, HvError::Denied),
    ] {
        let broken = Broken {
            inner: libvirt(vec![running(0, &disk, &disk)]),
            domain: None,
            xml: Some(error.clone()),
            only: Some(kind),
        };
        assert_eq!(
            gather(&broken, &host(), &volume(), &[wanted(0, DiskPin::of(&[]))]),
            Err(Unreachable(error)),
            "{kind:?}"
        );
        let gone = Broken {
            inner: libvirt(vec![running(0, &disk, &disk)]),
            domain: None,
            xml: Some(HvError::NotFound),
            only: Some(kind),
        };
        assert_eq!(
            gather(&gone, &host(), &volume(), &[wanted(0, DiskPin::of(&[]))]),
            Ok(vec![]),
            "{kind:?}"
        );
    }
}

/// A libvirt that answers like `inner` except for what it is told to get wrong.
struct Broken {
    inner: FakeHypervisor,
    domain: Option<HvError>,
    xml: Option<HvError>,
    /// The kind of XML that fails; `None` is both.
    only: Option<XmlKind>,
}

impl Hypervisor for Broken {
    fn connection(&self) -> Connection {
        self.inner.connection()
    }
    fn capabilities(&self) -> sysdeck_libvirt::Capabilities {
        self.inner.capabilities()
    }
    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        self.inner.list_domains()
    }
    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        match &self.domain {
            Some(error) => Err(error.clone()),
            None => self.inner.domain(uuid),
        }
    }
    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        match &self.xml {
            Some(error) if self.only.is_none_or(|only| only == kind) => Err(error.clone()),
            _ => self.inner.domain_xml(uuid, kind),
        }
    }
    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        self.inner.domain_stats()
    }
    fn apply(&self, verified: &Verified) -> Result<(), HvError> {
        self.inner.apply(verified)
    }
}

#[test]
fn nothing_is_asked_for_a_profile_with_no_machines() {
    let hv = libvirt(vec![running(0, "", "")]);
    assert_eq!(gather(&hv, &host(), &volume(), &[]).unwrap(), []);
    assert_eq!(hv.calls(), []);
}

#![allow(clippy::unwrap_used)]

//! The pass with a clock that does not wait and a libvirt that answers as it is told. The helpers are
//! shared with `tests_errors`.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

use sysdeck_backup_guest::{DiskPin, OnAgentFailure, Record};
use sysdeck_backup_snap::{LvmName, Source};
use sysdeck_libvirt::{
    Capabilities, DomainInfo, DomainStats, DomainXml, FakeHypervisor, HvError, Verified, World,
    XmlKind, sample_uuid,
};
use sysdeck_machine_spec::Connection;
use sysdeck_machine_xml::guest_disks;
use sysdeck_testutil::TempDir;

use super::*;
use crate::{clock::FakeClock, fake::FakeHost, host::Dev};

pub(super) const RUN: u64 = 7;
pub(super) const LV: Dev = Dev {
    major: 253,
    minor: 3,
};
pub(super) const TABLE: &str = "30 22 253:3 / /var/lib/libvirt rw - ext4 /dev/mapper/vg0-vms rw\n";

pub(super) fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&sample_uuid(index)).unwrap()
}

/// A libvirt that does what the fake does, spends the time that it is told, fails as it is told, and
/// says in what order it was asked and what the journal said at the moment of each freeze.
pub(super) struct Scripted {
    pub inner: FakeHypervisor,
    pub(super) clock: Arc<FakeClock>,
    pub(super) journal: std::path::PathBuf,
    pub freeze_cost: Mutex<u64>,
    pub thaw_cost: Mutex<u64>,
    pub freeze_errors: Mutex<HashMap<DomainUuid, VecDeque<HvError>>>,
    pub thaw_errors: Mutex<HashMap<DomainUuid, VecDeque<HvError>>>,
    pub log: Mutex<Vec<String>>,
    pub journal_at_freeze: Mutex<Vec<String>>,
}

impl Scripted {
    pub fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn fail_freeze(&self, uuid: DomainUuid, errors: &[HvError]) {
        self.freeze_errors
            .lock()
            .unwrap()
            .insert(uuid, errors.iter().cloned().collect());
    }

    pub fn fail_thaw(&self, uuid: DomainUuid, errors: &[HvError]) {
        self.thaw_errors
            .lock()
            .unwrap()
            .insert(uuid, errors.iter().cloned().collect());
    }
}

fn scripted(
    map: &Mutex<HashMap<DomainUuid, VecDeque<HvError>>>,
    uuid: DomainUuid,
) -> Option<HvError> {
    map.lock()
        .unwrap()
        .get_mut(&uuid)
        .and_then(VecDeque::pop_front)
}

impl Hypervisor for Scripted {
    fn connection(&self) -> Connection {
        self.inner.connection()
    }
    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }
    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        self.inner.list_domains()
    }
    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        self.inner.domain(uuid)
    }
    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        self.inner.domain_xml(uuid, kind)
    }
    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        self.inner.domain_stats()
    }
    fn apply(&self, verified: &Verified) -> Result<(), HvError> {
        self.inner.apply(verified)
    }
    fn freeze_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("freeze {}", index_of(uuid)));
        let said = fs::read_to_string(&self.journal).unwrap_or_default();
        self.journal_at_freeze.lock().unwrap().push(said);
        self.clock.advance(*self.freeze_cost.lock().unwrap());
        match scripted(&self.freeze_errors, uuid) {
            Some(error) => Err(error),
            None => self.inner.freeze_guest(uuid),
        }
    }
    fn thaw_guest(&self, uuid: DomainUuid) -> Result<u32, HvError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("thaw {}", index_of(uuid)));
        self.clock.advance(*self.thaw_cost.lock().unwrap());
        match scripted(&self.thaw_errors, uuid) {
            Some(error) => Err(error),
            None => self.inner.thaw_guest(uuid),
        }
    }
}

/// `sample_uuid(i)` ends in `i + 1` in hex.
fn index_of(uuid: DomainUuid) -> usize {
    usize::try_from(u128::from_be_bytes(uuid.to_bytes()) & 0xffff_ffff).unwrap() - 1
}

pub(super) struct Rig {
    pub runtime: TempDir,
    pub runtime_dir: StateDir,
    pub state_dir: StateDir,
    pub state: TempDir,
    pub clock: Arc<FakeClock>,
    pub libvirt: Scripted,
    pub host: FakeHost,
}

pub(super) fn disk_of(index: usize) -> String {
    format!(
        "<disk type='file' device='disk'><source file='/var/lib/libvirt/images/m{index}.qcow2'/></disk>"
    )
}

pub(super) fn domain_xml(devices: &str) -> Vec<u8> {
    format!("<domain type='kvm'><name>vm</name><devices>{devices}</devices></domain>").into_bytes()
}

fn folder(name: &str) -> TempDir {
    let dir = TempDir::new(name);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

/// `count` machines that run, with an agent that answers, each with one disk on the volume.
pub(super) fn rig(count: usize) -> Rig {
    let (runtime, state) = (folder("guest-pass-run"), folder("guest-pass-state"));
    let clock = Arc::new(FakeClock::new(1_000_000));
    let mut world = World::sample(count);
    let mut host = FakeHost::new().mounts(TABLE).block("/dev/vg0/vms", LV);
    for (index, domain) in world.domains.iter_mut().enumerate() {
        domain.raw.state = 1;
        domain.xml_inactive = domain_xml(&disk_of(index));
        domain.xml_live = domain_xml(&disk_of(index));
        host = host.file(&format!("/var/lib/libvirt/images/m{index}.qcow2"), LV);
    }
    let libvirt = Scripted {
        inner: FakeHypervisor::new(Connection::System, world),
        clock: clock.clone(),
        journal: runtime.path().join(format!("{:016x}.frozen", RUN)),
        freeze_cost: Mutex::new(0),
        thaw_cost: Mutex::new(0),
        freeze_errors: Mutex::default(),
        thaw_errors: Mutex::default(),
        log: Mutex::default(),
        journal_at_freeze: Mutex::default(),
    };
    Rig {
        runtime_dir: StateDir::open(runtime.path()).unwrap(),
        state_dir: StateDir::open(state.path()).unwrap(),
        runtime,
        state,
        clock,
        libvirt,
        host,
    }
}

pub(super) fn volume() -> VolumeOfRun {
    VolumeOfRun {
        source: Source::Lvm {
            vg: LvmName::new("vg0").unwrap(),
            lv: LvmName::new("vms").unwrap(),
        },
        mount_point: "/var/lib/libvirt".to_owned(),
    }
}

pub(super) fn wanted(index: usize, policy: OnAgentFailure) -> Wanted {
    let pin = DiskPin::of(&guest_disks(&domain_xml(&disk_of(index))).unwrap());
    Wanted {
        uuid: uuid(index),
        pin,
        on_agent_failure: policy,
        accept_inconsistent: false,
    }
}

pub(super) const CONTINUE: OnAgentFailure = OnAgentFailure::Continue;
pub(super) const ABORT: OnAgentFailure = OnAgentFailure::Abort;

pub(super) fn begin<'a>(
    rig: &'a Rig,
    wanted: Vec<Wanted>,
) -> Result<Pass<'a, Scripted, FakeClock>, Refused> {
    Pass::begin(
        &rig.libvirt,
        &rig.host,
        &*rig.clock,
        Request {
            run: RunId::new(RUN),
            volume: volume(),
            wanted,
            runtime: &rig.runtime_dir,
            state: &rig.state_dir,
        },
    )
}

pub(super) fn all(count: usize, policy: OnAgentFailure) -> Vec<Wanted> {
    (0..count).map(|index| wanted(index, policy)).collect()
}

pub(super) fn record(rig: &Rig) -> Record {
    let text = fs::read_to_string(rig.state.path().join("last")).unwrap();
    Record::parse(&text).unwrap()
}

pub(super) fn journal(rig: &Rig) -> Option<String> {
    fs::read_to_string(rig.runtime.path().join(format!("{:016x}.frozen", RUN))).ok()
}

pub(super) fn outcome(pass: &Pass<'_, Scripted, FakeClock>, index: usize) -> Outcome {
    pass.outcomes()
        .iter()
        .find(|(who, _)| *who == uuid(index))
        .unwrap()
        .1
}

/// The lock of the run is free: nothing holds it.
pub(super) fn lock_is_free(rig: &Rig) -> bool {
    let dir = StateDir::open(rig.runtime.path()).unwrap();
    !dir.is_locked(&format!("{:016x}.lock", RUN)).unwrap()
}

pub(super) fn frozen_now(rig: &Rig) -> Vec<DomainUuid> {
    rig.libvirt.inner.frozen()
}

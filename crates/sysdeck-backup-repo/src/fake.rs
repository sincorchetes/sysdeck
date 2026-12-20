//! An in-memory [`Repository`] for the tests of the crates that use the trait. It reads no
//! disk: a test seeds the folders it wants to back up and breaks the repository on purpose
//! (marker, device, lock, damage). It passes the same contract suite as the real one.

mod forget;
mod keep;
mod read;
mod records;

pub use records::Record;

use keep::{excluded, hex64};

use crate::{
    error::RepoError,
    id::{NodeId, RepoId, SnapshotId},
    incomplete::{Pruned, Settled},
    info::{CheckReport, CheckScope, Listing, NodeInfo, NodeListing, SnapshotInfo},
    limits::MAX_SNAPSHOTS,
    password::Password,
    path::{SourceRoot, TreePath},
    repository::Repository,
    retention::{
        Forgotten, KeepPolicy, Planned, PruneSummary, RepoPin, Retention, RetentionPlan, Skip,
    },
    spec::BackupSpec,
    text::sanitize,
};
use std::collections::BTreeMap;
use std::io::Write;

type Files = BTreeMap<String, Record>;

#[derive(Clone)]
struct Stored {
    info: SnapshotInfo,
    files: Files,
}

/// See the module documentation.
#[derive(Clone)]
pub struct FakeRepository {
    keys: Vec<String>,
    id: RepoId,
    device: u64,
    marker: bool,
    locked: bool,
    offline: bool,
    unfiltered: bool,
    damaged: bool,
    sources: BTreeMap<String, Files>,
    snapshots: Vec<Stored>,
    clock: i64,
    noted: Vec<SnapshotId>,
    unused: u64,
}

impl FakeRepository {
    pub fn init(password: &Password) -> Self {
        Self {
            keys: vec![password.expose().to_owned()],
            id: RepoId::new(&hex64(0xabab)).unwrap_or_else(|_| unreachable!()),
            device: 1,
            marker: true,
            locked: false,
            offline: false,
            unfiltered: false,
            damaged: false,
            sources: BTreeMap::new(),
            snapshots: Vec::new(),
            clock: 1_000_000,
            noted: Vec::new(),
            unused: 0,
        }
    }

    /// A second handle on the same contents, opened with a password that must match a key.
    pub fn open(&self, password: &Password) -> Result<Self, RepoError> {
        if self.keys.iter().any(|k| k == password.expose()) {
            Ok(self.clone())
        } else {
            Err(RepoError::WrongPassword)
        }
    }

    /// What a folder holds, as `(relative path, bytes)`.
    pub fn seed(&mut self, root: &SourceRoot, files: &[(&str, &[u8])]) {
        let entry = self.sources.entry(root.as_str().to_owned()).or_default();
        entry.clear();
        entry.extend(
            files
                .iter()
                .map(|(p, d)| ((*p).to_owned(), Record::file(d))),
        );
    }

    /// What a folder holds, as `(relative path, record)`: for what a plain file cannot say, a record
    /// with its mode, owner, link or kind, which is what a hostile repository would hold.
    pub fn seed_records(&mut self, root: &SourceRoot, records: &[(&str, Record)]) {
        let entry = self.sources.entry(root.as_str().to_owned()).or_default();
        entry.clear();
        entry.extend(records.iter().map(|(p, r)| ((*p).to_owned(), r.clone())));
    }

    pub fn lose_marker(&mut self) {
        self.marker = false;
    }

    pub fn move_device(&mut self, device: u64) {
        self.device = device;
    }

    pub fn hold_lock(&mut self) {
        self.locked = true;
    }

    pub fn damage(&mut self) {
        self.damaged = true;
    }

    /// **For tests only**, like the rest of this fake. A repository whose listing does not keep out the
    /// names that are not plain: what a layer that
    /// forgot to would hand over, so that the program that writes can be seen to keep them out too.
    pub fn let_every_name_through(&mut self) {
        self.unfiltered = true;
    }

    /// The folder is gone (a disk not mounted).
    pub fn go_offline(&mut self) {
        self.offline = true;
    }
}

impl Repository for FakeRepository {
    fn pin(&self) -> RepoPin {
        RepoPin {
            id: self.id.clone(),
            device: self.device,
        }
    }

    fn backup(&mut self, spec: &BackupSpec) -> Result<SnapshotInfo, RepoError> {
        let source = self
            .sources
            .get(spec.root().as_str())
            .ok_or(RepoError::NotFound)?;
        let prefix = spec.recorded_path().in_snapshot();
        let files: Files = source
            .iter()
            .filter(|(path, _)| !excluded(spec, path))
            .map(|(path, record)| {
                let full = match prefix.as_str() {
                    "" => path.clone(),
                    base => format!("{base}/{path}"),
                };
                (full, record.clone())
            })
            .collect();
        self.clock += 60;
        let info = SnapshotInfo {
            id: SnapshotId::new(&hex64(self.clock.unsigned_abs()))
                .unwrap_or_else(|_| unreachable!()),
            time: self.clock,
            host: "fake-host".to_owned(),
            paths: vec![sanitize(spec.recorded_path().as_str())],
        };
        self.snapshots.push(Stored {
            info: info.clone(),
            files,
        });
        Ok(info)
    }

    fn snapshots(&self) -> Result<Vec<SnapshotInfo>, RepoError> {
        if self.snapshots.len() > MAX_SNAPSHOTS {
            return Err(RepoError::TooMany);
        }
        Ok(self.snapshots.iter().map(|s| s.info.clone()).collect())
    }

    fn plan_retention(&self, policy: &KeepPolicy, pin: &RepoPin) -> Result<Planned, RepoError> {
        if let Some(skip) = self.guards(pin) {
            return Ok(Planned::Skipped(skip));
        }
        let mut groups: BTreeMap<(&str, &[String]), Vec<usize>> = BTreeMap::new();
        for (i, s) in self.snapshots.iter().enumerate() {
            groups
                .entry((&s.info.host, &s.info.paths))
                .or_default()
                .push(i);
        }
        let mut forget = Vec::new();
        for members in groups.values() {
            let times: Vec<i64> = members
                .iter()
                .map(|&i| self.snapshots[i].info.time)
                .collect();
            let kept = keep::kept(&times, policy);
            for (n, &i) in members.iter().enumerate() {
                if !kept.contains(&n) {
                    forget.push(self.snapshots[i].info.id.clone());
                }
            }
        }
        if !self.snapshots.is_empty() && forget.len() == self.snapshots.len() {
            return Ok(Planned::Skipped(Skip::WouldForgetAll));
        }
        let keep_count = u32::try_from(self.snapshots.len() - forget.len()).unwrap_or(u32::MAX);
        Ok(Planned::Ready(RetentionPlan::new(
            *policy,
            pin.clone(),
            forget,
            keep_count,
        )))
    }

    fn apply_retention(&mut self, plan: &RetentionPlan) -> Result<Retention, RepoError> {
        let now = self.plan_retention(plan.policy(), plan.pin())?;
        if let Err(skip) = plan.confirm(now) {
            return Ok(Retention::Skipped(skip));
        }
        self.snapshots
            .retain(|s| !plan.forget().contains(&s.info.id));
        Ok(Retention::Applied {
            forgotten: plan.forget().to_vec(),
            pruned: PruneSummary::default(),
        })
    }

    fn forget(&mut self, id: &SnapshotId, pin: &RepoPin) -> Result<Forgotten, RepoError> {
        self.forget_one(id, pin)
    }

    fn incomplete(&self) -> Result<Vec<SnapshotId>, RepoError> {
        Ok(self.noted())
    }

    fn settle_incomplete(&mut self, pin: &RepoPin) -> Result<Settled, RepoError> {
        Ok(self.settle_noted(pin))
    }

    fn prune(&mut self, pin: &RepoPin) -> Result<Pruned, RepoError> {
        Ok(self.prune_unused(pin))
    }

    fn check(&self, _scope: CheckScope) -> Result<CheckReport, RepoError> {
        Ok(CheckReport {
            errors: u32::from(self.damaged),
            warnings: 0,
        })
    }

    fn list_dir(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<Listing, RepoError> {
        self.list(snapshot, dir)
    }

    fn read_file_at(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, RepoError> {
        self.bytes_at(snapshot, file, offset, len)
    }

    fn list_nodes(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<NodeListing, RepoError> {
        self.nodes(snapshot, dir)
    }

    fn node(&self, snapshot: &SnapshotId, path: &TreePath) -> Result<NodeInfo, RepoError> {
        self.entry_at(snapshot, path)
    }

    fn copy_file(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        content: &NodeId,
        size: u64,
        out: &mut dyn Write,
    ) -> Result<u64, RepoError> {
        self.copy_out(snapshot, file, content, size, out)
    }

    fn add_key(&mut self, new: &Password) -> Result<(), RepoError> {
        self.keys.push(new.expose().to_owned());
        Ok(())
    }
}

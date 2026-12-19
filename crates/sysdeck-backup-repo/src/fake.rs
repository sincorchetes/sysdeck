//! An in-memory [`Repository`] for the tests of the crates that use the trait. It reads no
//! disk: a test seeds the folders it wants to back up and breaks the repository on purpose
//! (marker, device, lock, damage). It passes the same contract suite as the real one.

mod keep;

use keep::{excluded, fingerprint, hex64};

use crate::{
    error::RepoError,
    id::{NodeId, RepoId, SnapshotId},
    info::{CheckReport, CheckScope, EntryKind, Listing, SnapshotInfo, TreeEntry},
    limits::{MAX_ENTRIES_PER_DIR, MAX_READ_BYTES, MAX_SNAPSHOTS},
    password::Password,
    path::{SourceRoot, TreePath},
    repository::Repository,
    retention::{KeepPolicy, Planned, PruneSummary, RepoPin, Retention, RetentionPlan, Skip},
    spec::BackupSpec,
    text::sanitize,
};
use std::collections::BTreeMap;

type Files = BTreeMap<String, Vec<u8>>;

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
    damaged: bool,
    sources: BTreeMap<String, Files>,
    snapshots: Vec<Stored>,
    clock: i64,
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
            damaged: false,
            sources: BTreeMap::new(),
            snapshots: Vec::new(),
            clock: 1_000_000,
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
        entry.extend(files.iter().map(|(p, d)| ((*p).to_owned(), d.to_vec())));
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

    /// The folder is gone (a disk not mounted).
    pub fn go_offline(&mut self) {
        self.offline = true;
    }

    fn snapshot(&self, id: &SnapshotId) -> Result<&Stored, RepoError> {
        self.snapshots
            .iter()
            .find(|s| &s.info.id == id)
            .ok_or(RepoError::NotFound)
    }

    fn guards(&self, pin: &RepoPin) -> Option<Skip> {
        if self.offline {
            Some(Skip::Unreachable)
        } else if pin.id != self.id {
            Some(Skip::WrongRepository)
        } else if !self.marker {
            Some(Skip::MarkerMissing)
        } else if pin.device != self.device {
            Some(Skip::WrongDevice)
        } else if self.locked {
            Some(Skip::Locked)
        } else if self.damaged {
            Some(Skip::CheckFailed)
        } else {
            None
        }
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
            .map(|(path, data)| {
                let full = match prefix.as_str() {
                    "" => path.clone(),
                    base => format!("{base}/{path}"),
                };
                (full, data.clone())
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

    fn check(&self, _scope: CheckScope) -> Result<CheckReport, RepoError> {
        Ok(CheckReport {
            errors: u32::from(self.damaged),
            warnings: 0,
        })
    }

    fn list_dir(&self, snapshot: &SnapshotId, dir: &TreePath) -> Result<Listing, RepoError> {
        let stored = self.snapshot(snapshot)?;
        let prefix = if dir.as_str().is_empty() {
            String::new()
        } else {
            format!("{}/", dir.as_str())
        };
        let mut found: BTreeMap<&str, (EntryKind, u64, Option<NodeId>)> = BTreeMap::new();
        for (path, data) in stored.files.range(prefix.clone()..) {
            let Some(rest) = path.strip_prefix(&prefix) else {
                break;
            };
            match rest.split_once('/') {
                Some((name, _)) => found.insert(name, (EntryKind::Folder, 0, None)),
                None => found.insert(
                    rest,
                    (EntryKind::File, data.len() as u64, Some(fingerprint(data))),
                ),
            };
        }
        let exists = !found.is_empty() || dir.as_str().is_empty();
        if !exists {
            return Err(RepoError::NotFound);
        }
        let mut listing = Listing::default();
        for (name, (kind, size, node)) in found {
            if !TreePath::is_addressable(name) {
                listing.hidden_names += 1;
            } else if listing.entries.len() == MAX_ENTRIES_PER_DIR {
                listing.truncated = true;
            } else {
                listing.entries.push(TreeEntry {
                    name: name.to_owned(),
                    kind,
                    size,
                    node,
                });
            }
        }
        Ok(listing)
    }

    fn read_file_at(
        &self,
        snapshot: &SnapshotId,
        file: &TreePath,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, RepoError> {
        if len > MAX_READ_BYTES {
            return Err(RepoError::TooMany);
        }
        let data = self
            .snapshot(snapshot)?
            .files
            .get(file.as_str())
            .ok_or(RepoError::NotFound)?;
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(data.len());
        Ok(data[start..].iter().take(len).copied().collect())
    }

    fn add_key(&mut self, new: &Password) -> Result<(), RepoError> {
        self.keys.push(new.expose().to_owned());
        Ok(())
    }
}

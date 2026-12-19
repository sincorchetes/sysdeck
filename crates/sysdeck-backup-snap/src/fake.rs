//! In-memory runner, journal and capture for the tests of this layer and of its callers. The
//! runner behaves like the facts measured in the VM: a thin snapshot does not mount before it is
//! activated, a snapshot that is mounted cannot be removed, an unmount of nothing is `Gone`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use crate::{
    error::RunnerError,
    limits::{Tenths, Usage},
    name::RunId,
    report::Step,
    runner::{Capture, CopyFailure, Journal, Owned, SnapshotRunner},
    volume::{Inspection, Layer, LvRef, LvUuid, Plan, SnapRef},
};

struct Made {
    snap: SnapRef,
    activated: bool,
}

pub struct FakeRunner {
    /// What `inspect` answers; a test changes it to make the origin another one.
    pub origin: Inspection,
    /// After this many `inspect` calls the origin becomes this one (a volume swapped under us).
    pub swap: Option<(usize, Inspection)>,
    /// The usage readings, one per call; the last one is repeated.
    pub usage: VecDeque<Usage>,
    failing: BTreeMap<Step, RunnerError>,
    pub calls: Vec<Step>,
    made: BTreeMap<String, Made>,
    mounted: BTreeSet<PathBuf>,
    inspects: usize,
    serial: u64,
}

impl FakeRunner {
    pub fn new(origin: Inspection) -> Self {
        let calm = Usage::Classic {
            used: Tenths::percent(1),
            invalid: false,
        };
        Self {
            origin,
            swap: None,
            usage: VecDeque::from([calm]),
            failing: BTreeMap::new(),
            calls: Vec::new(),
            made: BTreeMap::new(),
            mounted: BTreeSet::new(),
            inspects: 0,
            serial: 0,
        }
    }

    /// Every call of this step fails with `why`.
    pub fn fail(&mut self, step: Step, why: RunnerError) {
        self.failing.insert(step, why);
    }

    pub fn snapshots(&self) -> Vec<String> {
        self.made.keys().cloned().collect()
    }

    pub fn mounts(&self) -> Vec<PathBuf> {
        self.mounted.iter().cloned().collect()
    }

    fn enter(&mut self, step: Step) -> Result<(), RunnerError> {
        self.calls.push(step);
        self.failing.get(&step).map_or(Ok(()), |why| Err(*why))
    }
}

impl SnapshotRunner for FakeRunner {
    fn inspect(&mut self, _origin: &LvRef) -> Result<Inspection, RunnerError> {
        self.enter(Step::Inspect)?;
        self.inspects += 1;
        if let Some((after, other)) = &self.swap
            && self.inspects > *after
        {
            return Ok(other.clone());
        }
        Ok(self.origin.clone())
    }

    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        self.enter(Step::Create)?;
        if self.made.contains_key(plan.name.as_str()) {
            return Err(RunnerError::Failed);
        }
        self.serial += 1;
        let uuid = LvUuid::new(&format!("{:038}", self.serial)).map_err(|_| RunnerError::Failed)?;
        let snap = SnapRef {
            vg: plan.origin.vg.clone(),
            name: plan.name.clone(),
            uuid,
        };
        let thin = self.origin.layer == Layer::Thin;
        self.made.insert(
            plan.name.to_string(),
            Made {
                snap: snap.clone(),
                activated: !thin,
            },
        );
        Ok(snap)
    }

    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.enter(Step::Activate)?;
        let made = self
            .made
            .get_mut(snap.name.as_str())
            .ok_or(RunnerError::Gone)?;
        made.activated = true;
        Ok(())
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path, _options: &str) -> Result<(), RunnerError> {
        self.enter(Step::Mount)?;
        match self.made.get(snap.name.as_str()) {
            Some(made) if made.activated && made.snap == *snap => {}
            _ => return Err(RunnerError::Failed),
        }
        if !self.mounted.insert(at.to_path_buf()) {
            return Err(RunnerError::Busy);
        }
        Ok(())
    }

    fn usage(&mut self, _snap: &SnapRef) -> Result<Usage, RunnerError> {
        self.enter(Step::Usage)?;
        let reading = if self.usage.len() > 1 {
            self.usage.pop_front()
        } else {
            self.usage.front().copied()
        };
        reading.ok_or(RunnerError::Failed)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.enter(Step::Unmount)?;
        if self.mounted.remove(at) {
            Ok(())
        } else {
            Err(RunnerError::Gone)
        }
    }

    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.enter(Step::Remove)?;
        if !self
            .made
            .get(snap.name.as_str())
            .is_some_and(|made| made.snap == *snap)
        {
            return Err(RunnerError::Gone);
        }
        if !self.mounted.is_empty() {
            return Err(RunnerError::Busy);
        }
        self.made.remove(snap.name.as_str());
        Ok(())
    }
}

/// A journal in memory. `entries` is what a sweep would find after a crash.
#[derive(Default)]
pub struct MemoryJournal {
    pub entries: BTreeMap<RunId, Owned>,
    /// Every write, in order: what the journal said before each action.
    pub history: Vec<Owned>,
    /// Writing fails (the disk of `/run` is full, say).
    pub broken: bool,
}

impl Journal for MemoryJournal {
    fn record(&mut self, run: RunId, owned: &Owned) -> Result<(), RunnerError> {
        if self.broken {
            return Err(RunnerError::Failed);
        }
        self.history.push(owned.clone());
        self.entries.insert(run, owned.clone());
        Ok(())
    }

    fn clear(&mut self, run: RunId) -> Result<(), RunnerError> {
        if self.broken {
            return Err(RunnerError::Failed);
        }
        self.entries.remove(&run);
        Ok(())
    }
}

/// A copy that asks `go_on` `ticks` times, then ends with `end`.
pub struct FakeCapture {
    pub ticks: u32,
    pub end: Result<(), CopyFailure>,
    /// What it was asked to copy.
    pub seen: Option<PathBuf>,
}

impl FakeCapture {
    pub fn new(ticks: u32) -> Self {
        Self {
            ticks,
            end: Ok(()),
            seen: None,
        }
    }
}

impl Capture for FakeCapture {
    fn copy(&mut self, from: &Path, go_on: &mut dyn FnMut() -> bool) -> Result<(), CopyFailure> {
        self.seen = Some(from.to_path_buf());
        for _ in 0..self.ticks {
            if !go_on() {
                return Err(CopyFailure::Stopped);
            }
        }
        self.end
    }
}

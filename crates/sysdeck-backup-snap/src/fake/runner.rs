use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use crate::{
    error::RunnerError,
    limits::{Tenths, Usage},
    report::Step,
    runner::SnapshotRunner,
    volume::{Inspection, Layer, LvRef, LvUuid, Plan, SnapRef},
};

/// One logical volume of the fake system, ours or not.
pub(super) struct Lv {
    pub uuid: LvUuid,
    pub tagged: bool,
    pub activated: bool,
}

pub struct FakeRunner {
    /// What `inspect` answers; a test changes it to make the origin another one.
    pub origin: Inspection,
    /// After this many `inspect` calls the origin becomes this one (a volume swapped under us).
    pub swap: Option<(usize, Inspection)>,
    /// The usage readings, one per call; the last one is repeated.
    pub usage: VecDeque<Usage>,
    pub calls: Vec<Step>,
    pub(super) failing: BTreeMap<Step, RunnerError>,
    pub(super) lvs: BTreeMap<String, Lv>,
    /// Mount point to the name of the volume mounted there.
    pub(super) mounted: BTreeMap<PathBuf, String>,
    pub(super) serial: u64,
    pub(super) replace: Option<String>,
    inspects: usize,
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
            calls: Vec::new(),
            failing: BTreeMap::new(),
            lvs: BTreeMap::new(),
            mounted: BTreeMap::new(),
            serial: 0,
            replace: None,
            inspects: 0,
        }
    }

    /// Every call of this step fails with `why`.
    pub fn fail(&mut self, step: Step, why: RunnerError) {
        self.failing.insert(step, why);
    }

    /// The step works again (the disk came back, the volume is no longer busy).
    pub fn heal(&mut self, step: Step) {
        self.failing.remove(&step);
    }

    pub fn snapshots(&self) -> Vec<String> {
        self.lvs.keys().cloned().collect()
    }

    pub fn mounts(&self) -> Vec<PathBuf> {
        self.mounted.keys().cloned().collect()
    }

    pub(super) fn enter(&mut self, step: Step) -> Result<(), RunnerError> {
        self.calls.push(step);
        self.failing.get(&step).map_or(Ok(()), |why| Err(*why))
    }

    pub(super) fn next_uuid(&mut self) -> Result<LvUuid, RunnerError> {
        self.serial += 1;
        LvUuid::new(&format!("{:038}", self.serial)).map_err(|_| RunnerError::Failed)
    }

    fn holds(&self, snap: &SnapRef) -> bool {
        self.lvs
            .get(snap.name.as_str())
            .is_some_and(|lv| lv.uuid == snap.uuid)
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
        if self.lvs.contains_key(plan.name.as_str()) {
            return Err(RunnerError::Failed);
        }
        let uuid = self.next_uuid()?;
        let thin = self.origin.layer == Layer::Thin;
        let made = Lv {
            uuid: uuid.clone(),
            tagged: true,
            activated: !thin,
        };
        self.lvs.insert(plan.name.to_string(), made);
        Ok(SnapRef {
            vg: plan.origin.vg.clone(),
            name: plan.name.clone(),
            uuid,
        })
    }

    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.enter(Step::Activate)?;
        let lv = self
            .lvs
            .get_mut(snap.name.as_str())
            .ok_or(RunnerError::Gone)?;
        lv.activated = true;
        Ok(())
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path, _options: &str) -> Result<(), RunnerError> {
        self.enter(Step::Mount)?;
        let activated = self
            .lvs
            .get(snap.name.as_str())
            .is_some_and(|lv| lv.activated);
        if !activated || !self.holds(snap) {
            return Err(RunnerError::Failed);
        }
        if self.mounted.contains_key(at) {
            return Err(RunnerError::Busy);
        }
        self.mounted.insert(at.to_path_buf(), snap.name.to_string());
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
        self.mounted.remove(at).map(|_| ()).ok_or(RunnerError::Gone)
    }

    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.enter(Step::Remove)?;
        if !self.holds(snap) {
            return Err(RunnerError::Gone);
        }
        if self.mounted.values().any(|name| name == snap.name.as_str()) {
            return Err(RunnerError::Busy);
        }
        if self
            .lvs
            .get(snap.name.as_str())
            .is_some_and(|lv| !lv.tagged)
        {
            return Err(RunnerError::Failed);
        }
        self.lvs.remove(snap.name.as_str());
        Ok(())
    }
}

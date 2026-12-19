use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::{
    error::RunnerError,
    inventory::Liveness,
    name::RunId,
    receipt::Copied,
    runner::{Capture, CopyFailure, Journal, Owned},
};

/// A journal in memory. `entries` is what a sweep would find after a crash.
#[derive(Default)]
pub struct MemoryJournal {
    pub entries: BTreeMap<RunId, Owned>,
    /// Every write, in order: what the journal said before each action.
    pub history: Vec<Owned>,
    /// Writing fails (the disk of `/run` is full, say).
    pub broken: bool,
    /// Reading the list fails.
    pub unreadable: bool,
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

    fn list(&mut self) -> Result<Vec<(RunId, Owned)>, RunnerError> {
        if self.unreadable {
            return Err(RunnerError::Failed);
        }
        Ok(self.entries.iter().map(|(k, v)| (*k, v.clone())).collect())
    }
}

/// Which runs are alive, as the lock of a run would say.
#[derive(Default)]
pub struct FakeLive {
    pub alive: BTreeSet<RunId>,
    /// The question cannot be answered.
    pub broken: bool,
    /// After this many questions the run becomes alive (it started while the sweep was going).
    pub wake: Option<(usize, RunId)>,
    asked: usize,
}

impl Liveness for FakeLive {
    fn holds(&mut self, run: RunId) -> Result<bool, RunnerError> {
        if self.broken {
            return Err(RunnerError::Failed);
        }
        self.asked += 1;
        if let Some((after, woken)) = self.wake
            && self.asked > after
        {
            self.alive.insert(woken);
        }
        Ok(self.alive.contains(&run))
    }
}

/// A copy that asks `go_on` `ticks` times, then ends with `end`.
pub struct FakeCapture {
    pub ticks: u32,
    pub end: Result<Copied, CopyFailure>,
    /// What it was asked to copy.
    pub seen: Option<PathBuf>,
}

impl FakeCapture {
    pub fn new(ticks: u32) -> Self {
        Self {
            ticks,
            end: Ok(Copied::Nothing),
            seen: None,
        }
    }
}

impl Capture for FakeCapture {
    fn copy(
        &mut self,
        from: &Path,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<Copied, CopyFailure> {
        self.seen = Some(from.to_path_buf());
        for _ in 0..self.ticks {
            if !go_on() {
                return Err(CopyFailure::Stopped);
            }
        }
        self.end.clone()
    }
}

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use super::*;

pub struct Yard {
    pub runner: FakeRunner,
    pub journal: MemoryJournal,
    pub live: FakeLive,
}

pub fn ours(run: u64) -> String {
    SnapshotName::new(NOW, RunId::new(run)).unwrap().to_string()
}

pub fn mount_of(run: u64) -> PathBuf {
    PathBuf::from(format!("/run/sysdeck-backup/{:016x}", run))
}

pub fn owned(run: u64, mount: Option<PathBuf>) -> Owned {
    Owned {
        vg: LvmName::new("vg0").unwrap(),
        snapshot: SnapshotName::parse(&ours(run)).unwrap(),
        mount,
    }
}

impl Yard {
    pub fn new() -> Self {
        Self {
            runner: FakeRunner::new(origin(Layer::Classic)),
            journal: MemoryJournal::default(),
            live: FakeLive::default(),
        }
    }

    /// What a run killed in the middle leaves: the snapshot, the mount and the journal.
    pub fn killed_run(&mut self, run: u64) {
        let at = mount_of(run);
        self.runner.seed(&ours(run), true, Some(&at));
        self.journal
            .entries
            .insert(RunId::new(run), owned(run, Some(at)));
    }

    pub fn sweep(&mut self) -> Result<SweepReport, SweepError> {
        let config = config();
        Sweeper {
            config: &config,
            runner: &mut self.runner,
            journal: &mut self.journal,
            live: &mut self.live,
        }
        .sweep()
    }
}

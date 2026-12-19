#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use sysdeck_backup_snap::*;

pub const NOW: u64 = 1_800_000_000;

pub fn uuid(n: u8) -> LvUuid {
    LvUuid::new(&format!("{:038}", n)).unwrap()
}

pub fn pin() -> LvRef {
    LvRef {
        vg: LvmName::new("vg0").unwrap(),
        lv: LvmName::new("data").unwrap(),
        uuid: uuid(0),
    }
}

pub fn origin(layer: Layer) -> Inspection {
    let pool = (layer == Layer::Thin).then_some(PoolUse {
        data: Tenths::percent(10),
        meta: Tenths::percent(5),
    });
    Inspection {
        at: pin(),
        bytes: 40 * GIB,
        fs: FsKind::Xfs,
        layer,
        vg_free: 100 * GIB,
        pool,
    }
}

pub fn request() -> Request {
    Request {
        pin: pin(),
        run: RunId::new(0xab),
        now: NOW,
    }
}

pub fn config() -> Config {
    Config {
        run_dir: PathBuf::from("/run/sysdeck-backup"),
        limits: Limits::default(),
    }
}

pub struct World {
    pub runner: FakeRunner,
    pub journal: MemoryJournal,
    pub capture: FakeCapture,
}

impl World {
    pub fn new(layer: Layer) -> Self {
        Self {
            runner: FakeRunner::new(origin(layer)),
            journal: MemoryJournal::default(),
            capture: FakeCapture::new(3),
        }
    }

    pub fn run(&mut self) -> Report {
        let config = config();
        Cycle {
            config: &config,
            runner: &mut self.runner,
            journal: &mut self.journal,
            capture: &mut self.capture,
        }
        .run(&request())
    }

    /// The invariant of every end: nothing is left that the report does not name.
    pub fn assert_honest(&self, report: &Report) {
        let is_snap = |l: &&Leftover| matches!(l.resource, Resource::Snapshot(_));
        let is_mount = |l: &&Leftover| matches!(l.resource, Resource::Mount(_));
        assert_eq!(
            self.runner.snapshots().len(),
            report.left.iter().filter(is_snap).count()
        );
        assert_eq!(
            self.runner.mounts().len(),
            report.left.iter().filter(is_mount).count()
        );
        assert_eq!(
            report.end == State::Done,
            report.cause.is_none() && report.left.is_empty()
        );
    }
}
pub mod yard;

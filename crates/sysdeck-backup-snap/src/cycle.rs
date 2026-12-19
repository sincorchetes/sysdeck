//! One run of a snapshot: check, pin, snapshot, mount, copy, check again, then the cleanup,
//! which is **unconditional**: whatever failed, each cleanup step runs, and what cannot be
//! removed is reported and left in the journal for the sweep, never hidden.

use std::path::{Path, PathBuf};

use crate::error::RunnerError;
use crate::{
    limits::{Limits, Verdict},
    mount,
    name::{RunId, SnapshotName},
    receipt::Copied,
    report::{Cause, Leftover, Report, Resource, Step},
    runner::{Capture, Journal, Owned, SnapshotRunner},
    state::{State, Walk},
    volume::{Inspection, Layer, LvRef, Plan, SnapRef},
};

pub struct Config {
    /// `/run/sysdeck-backup`: each run mounts in `<run_dir>/<run id>`.
    pub run_dir: PathBuf,
    pub limits: Limits,
}

pub struct Request {
    pub pin: LvRef,
    pub run: RunId,
    /// Unix seconds, given by the caller so that a test owns the clock.
    pub now: u64,
}

/// What the run holds right now, in the order it will give it back.
#[derive(Default)]
struct Held {
    owned: Option<Owned>,
    snap: Option<SnapRef>,
    mount: Option<PathBuf>,
    warned: Option<crate::limits::Space>,
    copied: Copied,
}

pub struct Cycle<'a, R, J, C> {
    pub config: &'a Config,
    pub runner: &'a mut R,
    pub journal: &'a mut J,
    pub capture: &'a mut C,
}

impl<R: SnapshotRunner, J: Journal, C: Capture> Cycle<'_, R, J, C> {
    pub fn run(&mut self, request: &Request) -> Report {
        let mut walk = Walk::new();
        let mut held = Held::default();
        let cause = self.forward(request, &mut walk, &mut held).err();
        self.cleanup(request, walk, held, cause)
    }

    fn forward(&mut self, req: &Request, walk: &mut Walk, held: &mut Held) -> Result<(), Cause> {
        let found = self.inspect(req)?;
        let size = self.config.limits.admit(&found).map_err(Cause::Refused)?;
        advance(walk, State::Checked)?;
        let name = SnapshotName::new(req.now, req.run).map_err(|_| Cause::Internal)?;
        self.inspect(req)?;
        let owned = Owned {
            vg: req.pin.vg.clone(),
            snapshot: name.clone(),
            mount: None,
        };
        self.note(req, held, owned)?;
        let plan = Plan {
            origin: req.pin.clone(),
            name,
            size,
        };
        let snap = self.runner.create(&plan).map_err(at(Step::Create))?;
        held.snap = Some(snap.clone());
        advance(walk, State::Snapshotted)?;
        if found.layer == Layer::Thin {
            self.runner.activate(&snap).map_err(at(Step::Activate))?;
        }
        self.inspect(req)?;
        let place = self.config.run_dir.join(req.run.to_string());
        let owned = Owned {
            mount: Some(place.clone()),
            ..held_owned(held)?
        };
        self.note(req, held, owned)?;
        held.mount = Some(place.clone());
        let options = mount::options(found.fs);
        self.runner
            .mount(&snap, &place, options)
            .map_err(at(Step::Mount))?;
        advance(walk, State::Mounted)?;
        advance(walk, State::Copying)?;
        self.copy(&place, &snap, held)?;
        advance(walk, State::Verified)
    }

    /// A live read that must still be the pinned volume.
    fn inspect(&mut self, req: &Request) -> Result<Inspection, Cause> {
        let found = self.runner.inspect(&req.pin).map_err(at(Step::Inspect))?;
        if found.at == req.pin {
            Ok(found)
        } else {
            Err(Cause::PinChanged)
        }
    }

    fn note(&mut self, req: &Request, held: &mut Held, owned: Owned) -> Result<(), Cause> {
        self.journal
            .record(req.run, &owned)
            .map_err(at(Step::Journal))?;
        held.owned = Some(owned);
        Ok(())
    }

    fn copy(&mut self, from: &Path, snap: &SnapRef, held: &mut Held) -> Result<(), Cause> {
        let limits = self.config.limits;
        let runner = &mut *self.runner;
        let mut stopped = None;
        let mut warned = None;
        let ended = self.capture.copy(from, &mut || match runner.usage(snap) {
            Ok(usage) => match limits.judge(&usage) {
                Verdict::Abort(space) => {
                    stopped = Some(space);
                    false
                }
                Verdict::Warn(space) => {
                    warned = Some(space);
                    true
                }
                Verdict::Fine => true,
            },
            Err(_) => {
                stopped = Some(crate::limits::Space::Unwatched);
                false
            }
        });
        held.warned = warned;
        if let Some(space) = stopped {
            return Err(Cause::Space(space));
        }
        held.copied = ended.map_err(Cause::Copy)?;
        let usage = self.runner.usage(snap).map_err(at(Step::Usage))?;
        match limits.judge(&usage) {
            Verdict::Abort(space) => Err(Cause::Space(space)),
            _ => Ok(()),
        }
    }

    fn cleanup(
        &mut self,
        req: &Request,
        mut walk: Walk,
        held: Held,
        cause: Option<Cause>,
    ) -> Report {
        let mut left = Vec::new();
        if let Some(place) = &held.mount {
            walk.to(State::Unmounting);
            match self.runner.unmount(place) {
                Ok(()) | Err(RunnerError::Gone) => {}
                Err(why) => left.push(Leftover {
                    resource: Resource::Mount(place.clone()),
                    why,
                }),
            }
        }
        if let Some(snap) = &held.snap {
            walk.to(State::Removing);
            match self.runner.remove(snap) {
                Ok(()) | Err(RunnerError::Gone) => {}
                Err(why) => {
                    let resource = Resource::Snapshot(snap.name.clone());
                    left.push(Leftover { resource, why });
                }
            }
        }
        self.close_journal(req, &held, &mut left);
        let end = match (left.is_empty(), cause.is_some() || walk.broken()) {
            (false, _) => State::Dirty,
            (true, true) => State::Aborted,
            (true, false) => State::Done,
        };
        walk.to(end);
        let cause = cause.or(walk.broken().then_some(Cause::Internal));
        Report {
            end: walk.state(),
            cause,
            left,
            warned: held.warned,
            copied: held.copied,
        }
    }

    /// Nothing left: the journal goes. Something left: it keeps naming exactly that.
    fn close_journal(&mut self, req: &Request, held: &Held, left: &mut Vec<Leftover>) {
        let Some(owned) = &held.owned else { return };
        let outcome = if left.is_empty() {
            self.journal.clear(req.run)
        } else {
            let mount = left.iter().find_map(|l| match &l.resource {
                Resource::Mount(place) => Some(place.clone()),
                _ => None,
            });
            self.journal.record(
                req.run,
                &Owned {
                    mount,
                    ..owned.clone()
                },
            )
        };
        if let Err(why) = outcome {
            left.push(Leftover {
                resource: Resource::Journal,
                why,
            });
        }
    }
}

fn at(step: Step) -> impl Fn(RunnerError) -> Cause {
    move |why| Cause::Step(step, why)
}

fn advance(walk: &mut Walk, next: State) -> Result<(), Cause> {
    if walk.to(next) {
        Ok(())
    } else {
        Err(Cause::Internal)
    }
}

fn held_owned(held: &Held) -> Result<Owned, Cause> {
    held.owned.clone().ok_or(Cause::Internal)
}

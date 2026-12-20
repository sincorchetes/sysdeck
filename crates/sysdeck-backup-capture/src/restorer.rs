//! The class that puts what a snapshot holds into a folder that is handed to a person
//! (`docs/design/backups.md`, "Restore"). It runs as the user of the repository with **`CAP_CHOWN` and
//! nothing else**, so it can write only what is its own and give it away, and it never opens what it
//! has given. The steps, in the order that matters:
//!
//! 1. who it is for is checked **again** (a person, never the user of this class or of the system);
//! 2. the repository is the pinned one;
//! 3. the work is done in a folder of its own, `.work/<run>`, which a lock marks as in use, so that
//!    the next restore takes what a killed one left and only that;
//! 4. the writer of `sysdeck-backup-restore` writes there, whole or not at all;
//! 5. the folder is moved, without replacing anything, to `<uid>/<run>`, **still its own** and shut
//!    (`0700`), where nobody else can enter;
//! 6. what is inside is given to the person from the leaves up, and **the folder itself last**: only
//!    then can the person enter.
//!
//! A restore that is killed between the move and the last step leaves a shut folder that only root can
//! take, which is the price of never giving a person a folder that is half given.

use std::ops::Range;
use std::path::Path;

use sysdeck_backup_repo::{NodeId, RepoError, RepoId, Repository, SnapshotId, TreePath};
use sysdeck_backup_restore::{
    Dir, Limits, Observer, Report, Request, RestoreError, Step, hand_over, remove_all, restore,
};
use sysdeck_backup_wire::{
    PEOPLE_GIDS, PEOPLE_UIDS, Progress, RestoreCounts, RestoreFailure, RestoreRequest, Restorer,
    Snapshots, Tree, TreeRequest,
};

use crate::lister;

/// The work that is not done yet, and what a killed restore left.
const WORK: &str = ".work";
/// A folder of a person is entered by anybody and listed by nobody: what is in it is shut.
const OF_A_PERSON: u32 = 0o711;

/// Who a restore may be given to: **people**, by their numbers, and not the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct People {
    pub uids: Range<u32>,
    pub gids: Range<u32>,
    /// The user of this class and any other that must never be given anything.
    pub except: Vec<u32>,
}

impl People {
    /// The numbers of the people of a machine (`1000` up to the dynamic users of systemd), and the
    /// groups from `100`, which is `users`; never the user that runs this.
    pub fn of_the_system() -> Self {
        Self {
            uids: PEOPLE_UIDS,
            gids: PEOPLE_GIDS,
            except: vec![rustix::process::getuid().as_raw()],
        }
    }

    fn accepts(&self, uid: u32, gid: u32) -> bool {
        self.uids.contains(&uid) && self.gids.contains(&gid) && !self.except.contains(&uid)
    }
}

pub struct RepoRestorer<R> {
    repo: R,
    pinned: RepoId,
    root: std::path::PathBuf,
    people: People,
    limits: Limits,
}

impl<R: Repository> RepoRestorer<R> {
    pub fn new(repo: R, pinned: RepoId, root: &Path, people: People) -> Self {
        Self {
            repo,
            pinned,
            root: root.to_path_buf(),
            people,
            limits: Limits::default(),
        }
    }

    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// What every request asks first: that this is the repository that root pinned.
    fn only_if_pinned(&self) -> Result<(), RestoreFailure> {
        if self.repo.pin().id == self.pinned {
            Ok(())
        } else {
            Err(RestoreFailure::Refused)
        }
    }
}

fn failure(error: RestoreError) -> RestoreFailure {
    match error {
        RestoreError::Changed => RestoreFailure::Changed,
        RestoreError::NotFound => RestoreFailure::Missing,
        RestoreError::TooMany | RestoreError::TooDeep => RestoreFailure::Limit,
        RestoreError::NoSpace => RestoreFailure::NoSpace,
        RestoreError::Source(RepoError::Busy) => RestoreFailure::Busy,
        _ => RestoreFailure::Failed,
    }
}

/// What stopped a restore, said once in the journal in the words of the closed list and then told to the
/// other end as a word of the wire: never a name from the repository.
fn stop(error: RestoreError) -> RestoreFailure {
    eprintln!("restore stopped: {error}");
    failure(error)
}

/// What the writer says as it goes, given to whoever is listening on the wire.
struct Tell<'a>(&'a mut dyn FnMut(Progress));

impl Observer for Tell<'_> {
    fn at(&mut self, _: Step) {}

    fn progress(&mut self, so_far: &Report) {
        (self.0)(Progress {
            files: so_far.files,
            bytes: so_far.bytes,
        });
    }
}

fn counts(report: &Report) -> RestoreCounts {
    RestoreCounts {
        folders: report.folders,
        files: report.files,
        bytes: report.bytes,
        links: report.links,
        links_skipped: report.links_skipped,
        specials_skipped: report.specials_skipped,
        special_bits_cleared: report.special_bits_cleared,
        world_write_cleared: report.world_write_cleared,
        xattrs_dropped: report.xattrs_dropped,
        names_refused: report.names_refused,
    }
}

/// The folder `name` of `parent`, made with `mode` if it is not there.
fn folder(parent: &Dir, name: &str, mode: u32) -> Result<Dir, RestoreError> {
    match parent.child(name) {
        Ok(found) => Ok(found),
        Err(_) => match parent.make_dir_with(name, mode) {
            Ok(made) => Ok(made),
            // Another restore made it a moment ago.
            Err(RestoreError::Duplicate) => parent.child(name),
            Err(other) => Err(other),
        },
    }
}

/// Takes what restores that were killed left in `.work`: every folder of it that nobody holds. Nothing
/// is taken if a restore is just beginning (it holds `.work` shared for a moment) or if one is
/// running (it holds its own folder).
pub(crate) fn sweep_abandoned(work: &Dir) -> Result<(), RestoreError> {
    if !work.take_alone()? {
        return Ok(());
    }
    let swept = abandoned(work);
    work.let_go()?;
    swept
}

fn abandoned(work: &Dir) -> Result<(), RestoreError> {
    for (name, _) in work.names()? {
        let name = std::str::from_utf8(&name).map_err(|_| RestoreError::Io)?;
        let Ok(left) = work.child(name) else { continue };
        if left.take_alone()? {
            remove_all(&left)?;
            work.remove_dir(name)?;
        }
    }
    Ok(())
}

impl<R: Repository> Restorer for RepoRestorer<R> {
    fn snapshots(&mut self) -> Result<Snapshots, RestoreFailure> {
        self.only_if_pinned()?;
        lister::snapshots(&self.repo)
    }

    fn tree(&mut self, request: &TreeRequest) -> Result<Tree, RestoreFailure> {
        self.only_if_pinned()?;
        lister::tree(&self.repo, request)
    }
    fn restore(
        &mut self,
        request: &RestoreRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        if !self.people.accepts(request.uid, request.gid) || self.only_if_pinned().is_err() {
            return Err(RestoreFailure::Refused);
        }
        let refused = |_| RestoreFailure::Refused;
        let snapshot = SnapshotId::new(&request.snapshot).map_err(refused)?;
        let expect = NodeId::new(&request.id).map_err(refused)?;
        let path = match request.path.trim_start_matches('/') {
            "" => TreePath::root(),
            inside => TreePath::new(inside).map_err(refused)?,
        };
        let run = request.run.to_string();
        let number = u64::from_str_radix(&run, 16).map_err(|_| RestoreFailure::Refused)?;

        let root = Dir::open(&self.root).map_err(stop)?;
        let work = folder(&root, WORK, 0o700).map_err(stop)?;
        sweep_abandoned(&work).map_err(stop)?;
        // While the folder of this run is made and marked, `.work` is shared, which keeps a sweep out.
        work.hold_shared().map_err(stop)?;
        let mine = work
            .make_dir_with(&run, 0o700)
            .map_err(|error| match error {
                RestoreError::Duplicate => RestoreFailure::Refused,
                other => stop(other),
            })?;
        mine.take_alone().map_err(stop)?;
        work.let_go().map_err(stop)?;

        let asked = Request {
            snapshot,
            path,
            expect,
            run: number,
            limits: self.limits,
        };
        let report = match restore(&self.repo, &asked, &mine, &mut Tell(progress)) {
            Ok(report) => report,
            Err(error) => {
                let _ = work.remove_dir(&run);
                return Err(stop(error));
            }
        };
        match deliver(&root, &work, &mine, &run, request) {
            Ok(()) => Ok(counts(&report)),
            Err(error) => {
                let _ = remove_all(&mine);
                let _ = work.remove_dir(&run);
                Err(stop(error))
            }
        }
    }
}

/// Moves the folder to the place of the person and gives it, the folder itself last.
fn deliver(
    root: &Dir,
    work: &Dir,
    mine: &Dir,
    run: &str,
    request: &RestoreRequest,
) -> Result<(), RestoreError> {
    let person = folder(root, &request.uid.to_string(), OF_A_PERSON)?;
    work.rename_into(run, &person, run)?;
    hand_over(mine, request.uid, request.gid)?;
    person.give(run, request.uid, request.gid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_way_a_restore_can_stop_is_a_word_of_the_wire() {
        for (error, word) in [
            (RestoreError::Changed, RestoreFailure::Changed),
            (RestoreError::NotFound, RestoreFailure::Missing),
            (RestoreError::TooMany, RestoreFailure::Limit),
            (RestoreError::TooDeep, RestoreFailure::Limit),
            (RestoreError::NoSpace, RestoreFailure::NoSpace),
            (RestoreError::Source(RepoError::Busy), RestoreFailure::Busy),
            (
                RestoreError::Source(RepoError::Corrupt),
                RestoreFailure::Failed,
            ),
            (RestoreError::NotEmpty, RestoreFailure::Failed),
            (RestoreError::Duplicate, RestoreFailure::Failed),
            (RestoreError::Io, RestoreFailure::Failed),
        ] {
            assert_eq!(failure(error), word, "{error:?}");
        }
    }
}

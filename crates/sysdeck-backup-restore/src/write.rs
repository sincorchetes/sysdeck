//! The writing, in the order that makes a cut harmless: a folder is `0700` until it is whole, a file
//! is made under a temporary name, filled, verified, given its mode and its time, and **only then**
//! given its name, without replacing anything.

use sysdeck_backup_repo::{EntryKind, NodeId, NodeInfo, Repository, SnapshotId, TreePath};

use crate::{
    cleanup::{STAGING, remove_all},
    dir::{Dir, set_file_mode, set_file_time},
    error::RestoreError,
    limits::Limits,
    link::stays_inside,
    plan::{self, Node},
    report::Report,
    step::{Observer, Step},
};

/// What was confirmed and what bounds it.
#[derive(Debug, Clone)]
pub struct Request {
    pub snapshot: SnapshotId,
    /// The file or folder of the snapshot to write.
    pub path: TreePath,
    /// The id of what the person confirmed (the content of a file, the tree of a folder).
    pub expect: NodeId,
    /// Names the temporary files.
    pub run: u64,
    pub limits: Limits,
}

/// Writes what `request` names into `target`, which must be an empty folder, under its own name. On
/// any failure everything that was written is taken back and `target` is empty again.
///
/// # Errors
///
/// Anything in [`RestoreError`]; nothing is written for the ones that come from the plan (`Changed`,
/// `TooMany`, `TooDeep`, `NoSpace`, `NotEmpty`, `Duplicate`, `NotFound`).
pub fn restore<R: Repository>(
    repo: &R,
    request: &Request,
    target: &Dir,
    observer: &mut dyn Observer,
) -> Result<Report, RestoreError> {
    if !target.is_empty()? {
        return Err(RestoreError::NotEmpty);
    }
    let plan = plan::build(
        repo,
        &request.snapshot,
        &request.path,
        &request.expect,
        &request.limits,
    )?;
    check_room(target, &plan)?;
    observer.at(Step::Planned);
    let mut writer = Writer {
        repo,
        snapshot: &request.snapshot,
        run: request.run,
        counter: 0,
        report: Report {
            names_refused: plan.names_refused,
            ..Report::default()
        },
        observer,
    };
    match writer.node(target, &plan.root, 0) {
        Ok(()) => Ok(writer.report),
        Err(error) => {
            let _ = remove_all(target);
            Err(error)
        }
    }
}

fn check_room(target: &Dir, plan: &plan::Plan) -> Result<(), RestoreError> {
    if target.room()?.fits(plan.bytes, plan.entries as u64) {
        Ok(())
    } else {
        Err(RestoreError::NoSpace)
    }
}

struct Writer<'a, R> {
    repo: &'a R,
    snapshot: &'a SnapshotId,
    run: u64,
    counter: u64,
    report: Report,
    observer: &'a mut dyn Observer,
}

/// The permission bits that are given: what the record said, without write for everybody. The
/// special bits are never in it. `cleared` counts what was not given.
fn given(info: &NodeInfo, report: &mut Report) -> u32 {
    if info.mode & 0o7000 != 0 {
        report.special_bits_cleared = report.special_bits_cleared.saturating_add(1);
    }
    if info.mode & 0o002 != 0 {
        report.world_write_cleared = report.world_write_cleared.saturating_add(1);
    }
    info.mode & 0o775
}

impl<R: Repository> Writer<'_, R> {
    fn node(&mut self, parent: &Dir, node: &Node, depth: usize) -> Result<(), RestoreError> {
        self.report.xattrs_dropped = self
            .report
            .xattrs_dropped
            .saturating_add(u64::from(node.info.xattrs));
        match node.info.kind {
            EntryKind::Folder => self.folder(parent, node, depth),
            EntryKind::File => self.file(parent, node),
            EntryKind::Symlink => self.link(parent, node, depth),
            EntryKind::Special => {
                self.report.specials_skipped = self.report.specials_skipped.saturating_add(1);
                Ok(())
            }
        }
    }

    fn folder(&mut self, parent: &Dir, node: &Node, depth: usize) -> Result<(), RestoreError> {
        let dir = parent.make_dir(&node.name)?;
        self.observer.at(Step::DirMade);
        let deeper = depth.checked_add(1).ok_or(RestoreError::TooDeep)?;
        for child in &node.children {
            self.node(&dir, child, deeper)?;
        }
        // Its own mode and time last, from the leaves up: it was `0700` while it was filled, and the
        // person who gets it can always enter it.
        dir.set_mode(given(&node.info, &mut self.report) | 0o700)?;
        dir.set_time(node.info.mtime)?;
        self.report.folders = self.report.folders.saturating_add(1);
        self.observer.at(Step::DirFinalized);
        Ok(())
    }

    fn file(&mut self, parent: &Dir, node: &Node) -> Result<(), RestoreError> {
        let id = node.info.id.as_ref().ok_or(RestoreError::Changed)?;
        // The number names the temporary file: one that cannot be counted is one file too many.
        self.counter = self.counter.checked_add(1).ok_or(RestoreError::TooMany)?;
        let staging = format!("{STAGING}{:016x}-{}", self.run, self.counter);
        let mut file = parent.create_file(&staging)?;
        self.observer.at(Step::StagingCreated);
        let written = self
            .repo
            .copy_file(self.snapshot, &node.path, id, node.info.size, &mut file);
        if written.is_err() {
            let _ = parent.unlink(&staging);
        }
        if written? != node.info.size {
            let _ = parent.unlink(&staging);
            return Err(RestoreError::Io);
        }
        self.observer.at(Step::ContentWritten);
        set_file_mode(&file, given(&node.info, &mut self.report))?;
        set_file_time(&file, node.info.mtime)?;
        self.observer.at(Step::ModeSet);
        parent.rename_noreplace(&staging, &node.name)?;
        self.report.files = self.report.files.saturating_add(1);
        self.report.bytes = self.report.bytes.saturating_add(node.info.size);
        self.observer.at(Step::Renamed);
        self.observer.progress(&self.report);
        Ok(())
    }

    fn link(&mut self, parent: &Dir, node: &Node, depth: usize) -> Result<(), RestoreError> {
        match node.info.link.as_deref() {
            Some(target) if stays_inside(target, depth) => {
                parent.symlink(target, &node.name)?;
                self.report.links = self.report.links.saturating_add(1);
                self.observer.at(Step::LinkMade);
            }
            _ => self.report.links_skipped = self.report.links_skipped.saturating_add(1),
        }
        Ok(())
    }
}

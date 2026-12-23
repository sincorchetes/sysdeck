//! What the runner asks of the commands and reads again before it acts.

use std::path::Path;

use sysdeck_backup_snap::{FsUuid, RunnerError, SnapError};

use super::CommandRunner;
use crate::{
    SnapRef,
    argv::{Call, DIR},
    exec::{Exec, ExecError, Host, Output},
    parse::{self, Listed, mounts},
};

impl<E: Exec, H: Host> CommandRunner<E, H> {
    pub(super) fn run(&mut self, call: Result<Call, SnapError>) -> Result<Output, RunnerError> {
        let call = call.map_err(|_| RunnerError::Failed)?;
        self.exec.run(&call).map_err(|error| match error {
            ExecError::TimedOut => RunnerError::TimedOut,
            ExecError::Spawn | ExecError::TooMuch => RunnerError::Failed,
        })
    }

    /// The output of a command that has to end well.
    pub(crate) fn must(&mut self, call: Result<Call, SnapError>) -> Result<String, RunnerError> {
        let output = self.run(call)?;
        if output.success {
            Ok(output.stdout)
        } else {
            Err(RunnerError::Failed)
        }
    }

    pub(crate) fn table(&mut self) -> Result<String, RunnerError> {
        self.host.mountinfo().map_err(|_| RunnerError::Failed)
    }

    pub(super) fn all(&mut self, top: &Path) -> Result<Vec<Listed>, RunnerError> {
        let text = self.must(Call::list(top))?;
        parse::listing(&text).map_err(|_| RunnerError::Failed)
    }

    /// Whether anything of Btrfs is mounted at `at` (`None` if the table cannot say).
    pub(super) fn mounted_at(&mut self, at: &Path) -> Option<bool> {
        let table = self.table().ok()?;
        let all = mounts(&table).ok()?;
        let at = at.to_str()?;
        Some(all.iter().any(|m| m.at == at))
    }

    /// The top level at `top` is the file system `fs`: what is acted on is what the caller says it
    /// is, and the list of root's is held to by the name of the file system, so that one that is
    /// not on it cannot be reached by saying another name.
    pub(super) fn check_top(&mut self, top: &Path, fs: &FsUuid) -> Result<(), RunnerError> {
        let text = self.must(Call::fs_show(top))?;
        match parse::fs_uuid(&text) {
            Ok(found) if found == *fs => Ok(()),
            _ => Err(RunnerError::Failed),
        }
    }

    /// The snapshot as it is now, in our folder: `Gone` if it is not there, `Failed` if it is
    /// another one with the same name.
    pub(super) fn confirm(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        let wanted = format!("{DIR}/{}", snap.name.as_str());
        let live = self.all(top)?;
        match live.iter().find(|l| l.path == wanted) {
            None => Err(RunnerError::Gone),
            Some(l)
                if l.id != snap.id
                    || l.uuid != snap.uuid
                    || l.parent.as_ref() != Some(&snap.parent) =>
            {
                Err(RunnerError::Failed)
            }
            Some(_) => Ok(()),
        }
    }
}

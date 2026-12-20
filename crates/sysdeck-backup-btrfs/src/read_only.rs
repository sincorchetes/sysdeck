//! A file system that somebody has mounted **read-only** is not mounted by us. The mounts of one file
//! system share its superblock, and a read-write mount of it made it read-write for everybody (found on a
//! machine, `docs/design/backups.md`, "Btrfs, X4"): the one that mounted it, and the file system that
//! went read-only to protect itself after an error, would be written to by a backup. The disks are asked
//! of `btrfs` and looked for among the sources of the table of mounts.

use sysdeck_backup_snap::{FsUuid, RunnerError};

use crate::{
    argv::Call,
    command::CommandRunner,
    exec::{Exec, Host},
    parse::{self, mounts},
};

impl<E: Exec, H: Host> CommandRunner<E, H> {
    pub(crate) fn refuse_if_mounted_read_only(&mut self, fs: &FsUuid) -> Result<(), RunnerError> {
        let shown = self.must(Ok(Call::fs_devices(fs)))?;
        let disks = parse::devices(&shown).map_err(|_| RunnerError::Failed)?;
        let table = self.table()?;
        let all = mounts(&table).map_err(|_| RunnerError::Failed)?;
        let read_only = all.iter().any(|m| {
            m.fs_type == "btrfs" && m.read_only && disks.iter().any(|disk| disk == m.source)
        });
        if read_only {
            Err(RunnerError::Failed)
        } else {
            Ok(())
        }
    }
}

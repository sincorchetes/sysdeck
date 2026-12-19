//! `Inventory` on `lvs`: the snapshots of the system, which are the volumes that have an origin.

use sysdeck_backup_snap::{Inventory, LvmName, RunnerError, Seen, TAG};

use crate::{
    lvs::Row,
    mountinfo::Mount,
    runner::{LvmRunner, dm_path},
};

fn seen(row: Row, mounts: &[Mount]) -> Seen {
    let device = dm_path(&row.vg, &row.lv).to_string_lossy().into_owned();
    let mounted_at = mounts
        .iter()
        .find(|mount| mount.source == device)
        .map(|mount| mount.at.clone());
    Seen {
        tagged: row.tagged(TAG),
        vg: row.vg,
        lv: row.lv,
        uuid: row.uuid,
        mounted_at,
    }
}

impl Inventory for LvmRunner {
    fn list(&mut self) -> Result<Vec<Seen>, RunnerError> {
        let rows = self.rows(None)?;
        let mounts = self.mounts()?;
        Ok(rows
            .into_iter()
            .filter(|row| row.origin.is_some())
            .map(|row| seen(row, &mounts))
            .collect())
    }

    fn find(&mut self, vg: &LvmName, lv: &LvmName) -> Result<Option<Seen>, RunnerError> {
        let mounts = self.mounts()?;
        Ok(self.lookup(vg, lv)?.map(|row| seen(row, &mounts)))
    }
}

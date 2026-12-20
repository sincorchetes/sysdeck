//! The id of a run, or of a sweep that holds a lock like one.

use std::fs::File;
use std::io::Read;

use sysdeck_backup_snap::RunId;

/// Eight bytes from the system, so that nobody has a say in it.
pub fn fresh_run() -> Option<RunId> {
    let mut bytes = [0u8; 8];
    File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut bytes)
        .ok()?;
    Some(RunId::new(u64::from_le_bytes(bytes)))
}

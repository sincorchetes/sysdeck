//! The state of each volume, in a folder of the user of the backups: one small file for each, whose
//! name is `<vg>~<lv>` (a `~` is never part of a name of LVM, so two volumes never share one), made
//! `0600`, written beside and renamed over, and synced, so that a run that is killed leaves the file
//! as it was or as it will be and never half of it. A link in the place of the file is not followed.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;
use sysdeck_backup_snap::LvmName;

use crate::{error::StateError, outcome::Outcome, state::VolumeState};

/// A record is one short line.
const MAX_FILE: u64 = 512;

fn file_of(dir: &Path, vg: &LvmName, lv: &LvmName) -> PathBuf {
    dir.join(format!("{vg}~{lv}"))
}

fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
}

/// `None` when nothing was ever written for the volume.
pub fn read(dir: &Path, vg: &LvmName, lv: &LvmName) -> Result<Option<VolumeState>, StateError> {
    let mut text = String::new();
    match open(&file_of(dir, vg, lv)) {
        Ok(file) => {
            file.take(MAX_FILE + 1)
                .read_to_string(&mut text)
                .map_err(|_| StateError::Io)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(StateError::Io),
    }
    if text.len() as u64 > MAX_FILE {
        return Err(StateError::Malformed(
            "a record of the state is one short line",
        ));
    }
    VolumeState::decode(&text).map(Some)
}

pub fn write(
    dir: &Path,
    vg: &LvmName,
    lv: &LvmName,
    state: &VolumeState,
) -> Result<(), StateError> {
    let target = file_of(dir, vg, lv);
    let mut staged = target.as_os_str().to_owned();
    staged.push(".new");
    let staged = PathBuf::from(staged);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(&staged)
        .map_err(|_| StateError::Io)?;
    file.write_all(state.encode().as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|_| StateError::Io)?;
    fs::rename(&staged, &target).map_err(|_| StateError::Io)?;
    File::open(dir)
        .and_then(|folder| folder.sync_all())
        .map_err(|_| StateError::Io)
}

/// What a run that ended `outcome` at `now` leaves. A record that cannot be read is replaced, not
/// obeyed: a damaged file must not stop the backups, and the run that ends is the newest word.
pub fn record(
    dir: &Path,
    vg: &LvmName,
    lv: &LvmName,
    now: u64,
    outcome: Outcome,
) -> Result<VolumeState, StateError> {
    let before = read(dir, vg, lv).ok().flatten().unwrap_or_default();
    let after = before.after(now, outcome);
    write(dir, vg, lv, &after)?;
    Ok(after)
}

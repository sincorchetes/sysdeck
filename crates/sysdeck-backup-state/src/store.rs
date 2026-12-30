//! The state of each volume, in a folder of the user of the backups: one small file for each, whose
//! name is `<vg>~<lv>` for a logical volume (a `~` is never part of a name of LVM) and `zfs=<pool>~<a>~<b>` for a
//! dataset (`Source::file_name`: the `=` and the `~` are in no name, so two sources never share one), made
//! `0640`, written beside and renamed over, and synced, so that a run that is killed leaves the file
//! as it was or as it will be and never half of it. A link in the place of the file is not followed.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::OFlags;
use sysdeck_backup_snap::{LvmName, Source};

use crate::{error::StateError, outcome::Outcome, state::VolumeState};

/// A record is one short line.
const MAX_FILE: u64 = 512;

/// The owner writes and the group reads, whatever the umask of the program is: the driver of the runs
/// and the calendar write the records, and the service on the bus, which is in their group and not
/// their user, reads them.
const MODE: u32 = 0o640;

fn file_of(dir: &Path, source: &Source) -> PathBuf {
    dir.join(source.file_name())
}

fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
}

/// `None` when nothing was ever written for the volume.
pub fn read(dir: &Path, vg: &LvmName, lv: &LvmName) -> Result<Option<VolumeState>, StateError> {
    read_of(dir, &Source::lvm(vg, lv))
}

/// The same for any source: a logical volume or a ZFS dataset.
pub fn read_of(dir: &Path, source: &Source) -> Result<Option<VolumeState>, StateError> {
    let mut text = String::new();
    match open(&file_of(dir, source)) {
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
    write_of(dir, &Source::lvm(vg, lv), state)
}

/// The same for any source.
pub fn write_of(dir: &Path, source: &Source, state: &VolumeState) -> Result<(), StateError> {
    let _held = hold(dir)?;
    write_held(dir, source, state)
}

/// The folder, locked for as long as the value lives: the driver of the runs and the calendar
/// both read a record, change it and write it, and two runs of one source may end at once, so
/// one waits for the other and no change is lost (finding A-29 of the audit of 2026-12-29). The
/// lock is on the folder, so no file is added to it.
fn hold(dir: &Path) -> Result<File, StateError> {
    let folder = File::open(dir).map_err(|_| StateError::Io)?;
    rustix::fs::flock(&folder, rustix::fs::FlockOperation::LockExclusive)
        .map_err(|_| StateError::Io)?;
    Ok(folder)
}

/// Writes the record beside and renames it over, with the folder held.
fn write_held(dir: &Path, source: &Source, state: &VolumeState) -> Result<(), StateError> {
    let target = file_of(dir, source);
    let mut staged = target.as_os_str().to_owned();
    staged.push(".new");
    let staged = PathBuf::from(staged);
    // One left by a writer that was killed is taken away, never written through.
    let _ = fs::remove_file(&staged);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(MODE)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(&staged)
        .map_err(|_| StateError::Io)?;
    file.set_permissions(Permissions::from_mode(MODE))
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
    record_of(dir, &Source::lvm(vg, lv), now, outcome)
}

/// The same for any source.
pub fn record_of(
    dir: &Path,
    source: &Source,
    now: u64,
    outcome: Outcome,
) -> Result<VolumeState, StateError> {
    let _held = hold(dir)?;
    let before = read_of(dir, source).ok().flatten().unwrap_or_default();
    let after = before.after(now, outcome);
    write_held(dir, source, &after)?;
    Ok(after)
}

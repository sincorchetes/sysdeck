//! A mountpoint walked on the disk, right before it is set (finding A-23 of the audit of
//! 2026-12-29).
//!
//! The text of a mountpoint is checked against the places the system stands on
//! (`names::is_mountpoint`), and that is not enough: `zfs-mount.service` mounts as root, at the
//! next start or when the panel asks, and a link anywhere in the path, or a folder on the way
//! that a user may change, would put the dataset where the text does not say. So the folders
//! that lead to it must be root's and written by nobody else, and no part of the path may be a
//! link. What is not there yet is made by ZFS, as root, when it mounts.

use std::{
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

/// Writing by the group or by the others.
const WRITTEN_BY_OTHERS: u32 = 0o022;

/// Whether the dataset can be mounted at `path`, as it is under `root` (`/`, or a folder of a
/// test): every part that is there is not a link, and every folder before the last is of
/// `owner` (root, or the user of a test) and written by nobody else.
pub fn plain_on_disk(root: &Path, path: &str, owner: u32) -> Result<(), String> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let mut here = root.to_path_buf();
    for (at, part) in parts.iter().enumerate() {
        here.push(part);
        let meta = match fs::symlink_metadata(&here) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("{path} cannot be looked at: {error}")),
        };
        if meta.file_type().is_symlink() {
            return Err(format!("{path} goes through a link"));
        }
        let leads = at.saturating_add(1) < parts.len();
        if leads && (meta.uid() != owner || meta.permissions().mode() & WRITTEN_BY_OTHERS != 0) {
            return Err(format!(
                "{path} goes through a folder that someone other than root may change"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

//! Whether a disk is free to be given to a new pool: a whole disk, with no partition used, no
//! holder (a volume, an array) and no mount. ZFS itself refuses one with a filesystem or a pool
//! on it, because `-f` is never sent.

use std::{
    fs,
    os::unix::fs::FileTypeExt,
    path::{Path, PathBuf},
};

/// The names of the partitions of `disk`, from sysfs.
fn partitions(class: &Path, disk: &str) -> Vec<String> {
    fs::read_dir(class.join(disk))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            name.starts_with(disk) && class.join(disk).join(name).join("partition").exists()
        })
        .collect()
}

fn has_holders(class: &Path, name: &str) -> bool {
    fs::read_dir(class.join(name).join("holders")).is_ok_and(|mut holders| holders.next().is_some())
}

/// `in_use` is the text of the mounts and swaps: a device is used when a line begins with it.
fn is_listed(in_use: &str, name: &str) -> bool {
    let path = format!("/dev/{name}");
    in_use
        .lines()
        .any(|line| line.split_whitespace().next() == Some(path.as_str()))
}

/// The disk `device` is, once links like `/dev/disk/by-id/...` are followed.
fn disk_name(device: &str) -> Result<String, String> {
    let real: PathBuf = fs::canonicalize(device).map_err(|e| format!("{device}: {e}"))?;
    let name = real
        .strip_prefix("/dev")
        .ok()
        .and_then(|rest| rest.to_str())
        .filter(|rest| !rest.contains('/'))
        .ok_or_else(|| format!("{device} is not a disk"))?;
    let is_block = fs::metadata(&real).is_ok_and(|meta| meta.file_type().is_block_device());
    if is_block {
        Ok(name.to_owned())
    } else {
        Err(format!("{device} is not a block device"))
    }
}

pub fn free(class: &Path, in_use: &str, device: &str) -> Result<(), String> {
    let name = disk_name(device)?;
    free_named(class, in_use, &name, device)
}

fn free_named(class: &Path, in_use: &str, name: &str, device: &str) -> Result<(), String> {
    if !class.join(name).exists() || class.join(name).join("partition").exists() {
        return Err(format!("{device} is not a whole disk"));
    }
    let parts = partitions(class, name);
    let used = std::iter::once(name.to_owned())
        .chain(parts)
        .any(|n| is_listed(in_use, &n) || has_holders(class, &n));
    if used {
        return Err(format!("{device} is in use"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;

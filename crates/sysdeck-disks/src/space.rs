//! Reading free and total capacity of mounted filesystems with `statvfs`.
//!
//! **Documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md):
//! UDisks2 reports the size of a block device and its mount points over D-Bus, but not how many
//! bytes of a mounted filesystem are free. `rustix::fs::statvfs` asks the kernel directly,
//! read-only and unprivileged, with no spawned process and no `unsafe` of ours.

use crate::model::Space;

/// Maximum byte length of a mount-point path accepted for `statvfs`.
const MAX_PATH: usize = 512;

/// Queries the mounted filesystem at `mount_point`, if `mount_point` is a bounded absolute path
/// without control characters or NUL bytes.
pub fn read_space(mount_point: &str) -> Option<Space> {
    if !mount_point.starts_with('/')
        || mount_point.len() > MAX_PATH
        || mount_point.chars().any(char::is_control)
    {
        return None;
    }
    let stats = rustix::fs::statvfs(mount_point).ok()?;
    let unit = if stats.f_frsize > 0 {
        stats.f_frsize
    } else {
        stats.f_bsize
    };
    let total = stats.f_blocks.checked_mul(unit)?;
    let available = stats.f_bavail.checked_mul(unit)?.min(total);
    (total > 0).then_some(Space { total, available })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_filesystem_reports_positive_total_and_rejects_bad_paths() {
        let root = read_space("/").expect("root statvfs");
        assert!(root.total > 0 && root.available <= root.total);
        assert_eq!(read_space("relative/path"), None);
        assert_eq!(read_space("/bad\npath"), None);
    }
}
